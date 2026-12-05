use discord_client_network::ws::WsClient;
use discord_client_network::*;
use futures_util::{SinkExt, StreamExt};
use rustls::ServerConfig;
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::{TlsAcceptor, server::TlsStream};
use tungstenite::http::HeaderMap;

const CIPHERS: &[u16] = &[
    4866, 4865, 4867, 49196, 49195, 52393, 49200, 49199, 52392, 255,
];
const GROUPS: &[u16] = &[29, 23, 24, 4588];
const SIGNATURES: &[u16] = &[
    0x0503, 0x0403, 0x0603, 0x0807, 0x0806, 0x0805, 0x0804, 0x0601, 0x0501, 0x0401, 0x0904, 0x0905,
    0x0906,
];
const EXTENSIONS: &[u16] = &[0, 5, 10, 11, 13, 23, 35, 43, 45, 51];

struct Server {
    listener: TcpListener,
    acceptor: TlsAcceptor,
    root: CertificateDer<'static>,
    port: u16,
}

impl Server {
    async fn new(alpn: &[&[u8]]) -> Self {
        let cert = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
        let root = cert.cert.der().clone();
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(cert.signing_key.serialize_der()));
        let provider = rustls::crypto::aws_lc_rs::default_provider();
        let mut config = ServerConfig::builder_with_provider(Arc::new(provider))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![root.clone()], key)
            .unwrap();
        config.alpn_protocols = alpn.iter().map(|p| p.to_vec()).collect();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        Self {
            listener,
            acceptor: TlsAcceptor::from(Arc::new(config)),
            root,
            port,
        }
    }

    async fn accept(&self) -> (Hello, TlsStream<TcpStream>) {
        let (stream, _) = self.listener.accept().await.unwrap();
        let mut buf = vec![0; 8192];
        let len = loop {
            let n = stream.peek(&mut buf).await.unwrap();
            if n >= 5 {
                let need = 5 + u16::from_be_bytes([buf[3], buf[4]]) as usize;
                if n >= need {
                    break need;
                }
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        };
        let hello = Hello::parse(&buf[..len]);
        (hello, self.acceptor.accept(stream).await.unwrap())
    }
}

struct Hello {
    ciphers: Vec<u16>,
    order: Vec<u16>,
    extensions: BTreeMap<u16, Vec<u8>>,
}

fn u16s(bytes: &[u8]) -> Vec<u16> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect()
}

impl Hello {
    fn parse(record: &[u8]) -> Self {
        let hello = &record[9..];
        let mut p = 2 + 32;
        p += 1 + hello[p] as usize;
        let n = u16::from_be_bytes([hello[p], hello[p + 1]]) as usize;
        let ciphers = u16s(&hello[p + 2..p + 2 + n]);
        p += 2 + n;
        p += 1 + hello[p] as usize;
        p += 2;
        let mut order = Vec::new();
        let mut extensions = BTreeMap::new();
        while p < hello.len() {
            let id = u16::from_be_bytes([hello[p], hello[p + 1]]);
            let n = u16::from_be_bytes([hello[p + 2], hello[p + 3]]) as usize;
            order.push(id);
            extensions.insert(id, hello[p + 4..p + 4 + n].to_vec());
            p += 4 + n;
        }
        Self {
            ciphers,
            order,
            extensions,
        }
    }

    fn ja4(&self) -> String {
        let hex = |ids: &[u16]| {
            ids.iter()
                .map(|id| format!("{id:04x}"))
                .collect::<Vec<_>>()
                .join(",")
        };
        let hash = |text: String| format!("{:x}", Sha256::digest(text))[..12].to_string();
        let alpn = match self.extensions.get(&16) {
            Some(e) => {
                let first = &e[3..3 + e[2] as usize];
                format!("{}{}", first[0] as char, first[first.len() - 1] as char)
            }
            None => "00".to_string(),
        };
        let mut ciphers = self.ciphers.clone();
        ciphers.sort();
        // sni and alpn are counted but not hashed
        let extensions: Vec<u16> = self
            .extensions
            .keys()
            .copied()
            .filter(|id| *id != 0 && *id != 16)
            .collect();
        let signatures = u16s(&self.extensions[&13][2..]);
        format!(
            "t13{}{:02}{:02}{alpn}_{}_{}",
            if self.extensions.contains_key(&0) {
                "d"
            } else {
                "i"
            },
            self.ciphers.len(),
            self.extensions.len(),
            hash(hex(&ciphers)),
            hash(format!("{}_{}", hex(&extensions), hex(&signatures))),
        )
    }

    fn check(&self, additional: &[u16], missing: &[u16]) {
        let mut expected = [EXTENSIONS, additional].concat();
        expected.retain(|id| !missing.contains(id));
        expected.sort();
        assert_eq!(self.ciphers, CIPHERS);
        assert_eq!(
            self.extensions.keys().copied().collect::<Vec<_>>(),
            expected
        );
        assert_eq!(u16s(&self.extensions[&10][2..]), GROUPS);
        assert_eq!(u16s(&self.extensions[&13][2..]), SIGNATURES);
        assert_eq!(self.extensions[&43], [4, 3, 4, 3, 3]);
        assert_eq!(self.extensions[&45], [1, 1]);
        // a single x25519 key share
        assert_eq!(self.extensions[&51][..6], [0, 36, 0, 29, 0, 32]);
    }
}

#[tokio::test]
async fn http_hello_and_h2_frames() {
    let server = Server::new(&[b"h2"]).await;
    let client = http::client_builder_with_roots(std::slice::from_ref(&server.root))
        .unwrap()
        .no_proxy()
        .build()
        .unwrap();
    let url = format!("https://localhost:{}/", server.port);
    let request = tokio::spawn(async move { client.get(url).send().await });

    let (hello, mut tls) = server.accept().await;
    hello.check(&[16], &[]);
    assert_eq!(hello.extensions[&16], b"\x00\x0c\x02h2\x08http/1.1");
    assert_eq!(hello.ja4(), fingerprint::JA4_REST);

    let mut preface = [0; 24];
    tls.read_exact(&mut preface).await.unwrap();
    assert_eq!(&preface, b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n");
    tls.write_all(&[0, 0, 0, 4, 0, 0, 0, 0, 0]).await.unwrap();

    let settings = b"\0\x02\0\0\0\0\0\x04\0\x20\0\0\0\x05\0\0\x40\0\0\x06\0\0\x40\0";
    let (head, payload) = read_frame(&mut tls).await;
    assert_eq!(head, [4, 0, 0, 0, 0, 0]);
    assert_eq!(payload, settings);

    let settings = settings
        .as_chunks::<6>()
        .0
        .iter()
        .map(|s| {
            let id = u16::from_be_bytes([s[0], s[1]]);
            let value = u32::from_be_bytes([s[2], s[3], s[4], s[5]]);
            format!("{id}:{value}")
        })
        .collect::<Vec<_>>()
        .join(";");

    let (head, payload) = read_frame(&mut tls).await;
    assert_eq!(head, [8, 0, 0, 0, 0, 0]);
    assert_eq!(payload, 5177345u32.to_be_bytes());
    let window = u32::from_be_bytes(payload.try_into().unwrap());

    // The SETTINGS ack may come first.
    let (mut head, mut payload) = read_frame(&mut tls).await;
    if head[0] == 4 {
        (head, payload) = read_frame(&mut tls).await;
    }
    assert_eq!(head, [1, 5, 0, 0, 0, 1]);
    // :method GET, :scheme https, :authority (literal), :path /
    assert_eq!(payload[..3], [0x82, 0x87, 0x41]);
    let authority_end = 4 + (payload[3] & 0x7f) as usize;
    assert_eq!(payload[authority_end], 0x84);
    // no PRIORITY frame, pseudo headers checked just above
    let akamai = format!("{settings}|{window}|0|m,s,a,p");
    assert_eq!(akamai, fingerprint::HTTP2_AKAMAI);

    request.abort();
}

async fn read_frame(tls: &mut TlsStream<TcpStream>) -> ([u8; 6], Vec<u8>) {
    let mut head = [0; 9];
    tls.read_exact(&mut head).await.unwrap();
    let mut payload = vec![0; u32::from_be_bytes([0, head[0], head[1], head[2]]) as usize];
    tls.read_exact(&mut payload).await.unwrap();
    (head[3..].try_into().unwrap(), payload)
}

#[tokio::test]
async fn ws_hello_resumption_and_frames() {
    let server = Server::new(&[]).await;
    let client = WsClient::with_roots(std::slice::from_ref(&server.root)).unwrap();
    let url = format!("wss://localhost:{}/?v=2", server.port);

    for resumed in [false, true] {
        let client = client.clone();
        let url = url.clone();
        let task = tokio::spawn(async move {
            let mut headers = HeaderMap::new();
            headers.insert("Origin", "https://discord.com".parse().unwrap());
            headers.insert("user-agent", "ua".parse().unwrap());
            let (mut ws, _) = client.connect(&url, headers).await.unwrap();
            ws.send(tungstenite::Message::text("hi")).await.unwrap();
            while let Some(Ok(_)) = ws.next().await {}
        });

        let (hello, mut tls) = server.accept().await;
        if resumed {
            // pre_shared_key replaces session_ticket, as in the Phoenix capture
            hello.check(&[41], &[35]);
            assert_eq!(hello.order.last(), Some(&41));
        } else {
            hello.check(&[], &[]);
            assert_eq!(hello.ja4(), fingerprint::JA4_GATEWAY);
        }

        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            request.push(tls.read_u8().await.unwrap());
        }
        let request = String::from_utf8(request).unwrap();
        let key = request
            .split("Sec-WebSocket-Key: ")
            .nth(1)
            .and_then(|s| s.split("\r\n").next())
            .unwrap();
        // same layout as Phoenix's captured upgrade
        let expected = format!(
            "GET /?v=2 HTTP/1.1\r\nHost: localhost:{}\r\nConnection: Upgrade\r\n\
             Upgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\n\
             user-agent: ua\r\nOrigin: https://discord.com\r\n\r\n",
            server.port
        );
        assert_eq!(request, expected);

        let accept = tungstenite::handshake::derive_accept_key(key.as_bytes());
        let response = format!(
            "HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\n\
             Upgrade: websocket\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
        );
        tls.write_all(response.as_bytes()).await.unwrap();

        // FIN + text, masked, 2 bytes, no reserved bits (no permessage-deflate)
        let mut frame = [0; 8];
        tls.read_exact(&mut frame).await.unwrap();
        assert_eq!(frame[..2], [0x81, 0x82]);
        assert_eq!([frame[6] ^ frame[2], frame[7] ^ frame[3]], *b"hi");
        // clean WS close, so the client reads the session tickets
        tls.write_all(&[0x88, 0]).await.unwrap();
        let _ = tls.shutdown().await;
        task.await.unwrap();
    }
}

async fn proxy(socks: bool, port: u16) -> (u16, tokio::task::JoinHandle<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let local = listener.local_addr().unwrap().port();
    let task = tokio::spawn(async move {
        let (mut client, _) = listener.accept().await.unwrap();
        let mut asked = Vec::new();
        if socks {
            // greeting, then user and password
            let mut greeting = [0; 2];
            client.read_exact(&mut greeting).await.unwrap();
            let mut methods = vec![0; greeting[1] as usize];
            client.read_exact(&mut methods).await.unwrap();
            assert!(methods.contains(&2));
            client.write_all(&[5, 2]).await.unwrap();
            for skip in [1, 0] {
                for _ in 0..skip {
                    client.read_u8().await.unwrap();
                }
                let mut value = vec![0; client.read_u8().await.unwrap() as usize];
                client.read_exact(&mut value).await.unwrap();
                asked.extend(value);
                asked.push(b' ');
            }
            client.write_all(&[1, 0]).await.unwrap();
            let mut head = [0; 4];
            client.read_exact(&mut head).await.unwrap();
            let len = match head[3] {
                1 => 4,
                4 => 16,
                _ => client.read_u8().await.unwrap() as usize,
            };
            let mut target = vec![0; len + 2];
            client.read_exact(&mut target).await.unwrap();
            asked.extend(&target[..len]);
            client
                .write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0])
                .await
                .unwrap();
        } else {
            while !asked.ends_with(b"\r\n\r\n") {
                asked.push(client.read_u8().await.unwrap());
            }
            client.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.unwrap();
        }
        let mut server = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        tokio::spawn(async move {
            let _ = tokio::io::copy_bidirectional(&mut client, &mut server).await;
        });
        asked
    });
    (local, task)
}

#[tokio::test]
async fn same_fingerprint_through_proxies() {
    for (scheme, socks) in [("http", false), ("socks5", true), ("socks5h", true)] {
        let server = Server::new(&[]).await;
        let (port, asked) = proxy(socks, server.port).await;
        let client = WsClient::with_roots(std::slice::from_ref(&server.root))
            .unwrap()
            .with_proxy(&format!("{scheme}://me:p%40ss@127.0.0.1:{port}"))
            .unwrap();
        let url = format!("wss://localhost:{}/", server.port);
        let task = tokio::spawn(async move { client.connect(&url, HeaderMap::new()).await });
        let (hello, _tls) = server.accept().await;
        assert_eq!(hello.ja4(), fingerprint::JA4_GATEWAY);
        let asked = asked.await.unwrap();
        let text = String::from_utf8_lossy(&asked);
        match scheme {
            "http" => {
                assert!(text.starts_with(&format!("CONNECT localhost:{} HTTP/1.1", server.port)));
                // base64 of me:p@ss
                assert!(text.contains("Proxy-Authorization: Basic bWU6cEBzcw=="));
            }
            "socks5h" => assert!(text.starts_with("me p@ss localhost")),
            _ => assert!(text.starts_with("me p@ss ") && !text.contains("localhost")),
        }
        task.abort();

        let server = Server::new(&[b"h2"]).await;
        let (port, asked) = proxy(socks, server.port).await;
        let client = http::client_builder_with_roots(std::slice::from_ref(&server.root))
            .unwrap()
            .proxy(reqwest::Proxy::all(format!("{scheme}://me:p%40ss@127.0.0.1:{port}")).unwrap())
            .build()
            .unwrap();
        let url = format!("https://localhost:{}/", server.port);
        let task = tokio::spawn(async move { client.get(url).send().await });
        let (hello, _tls) = server.accept().await;
        assert_eq!(hello.ja4(), fingerprint::JA4_REST);
        let asked = asked.await.unwrap();
        let text = String::from_utf8_lossy(&asked).to_lowercase();
        match scheme {
            "http" => assert!(text.contains("proxy-authorization: basic bwu6cebzcw==")),
            "socks5h" => assert!(text.starts_with("me p@ss localhost")),
            _ => assert!(text.starts_with("me p@ss ") && !text.contains("localhost")),
        }
        task.abort();
    }
}

#[test]
fn bad_proxy_urls() {
    for url in ["https://host:1", "ftp://host", "socks5://"] {
        let error = WsClient::new().with_proxy(url).err().unwrap();
        assert!(!error.to_string().contains("host:1"));
    }
    assert!(WsClient::new().with_proxy("user:secret@host:8080").is_ok());
}
