use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use percent_encoding::percent_decode_str;
use reqwest::Url;
use std::io::{Error, ErrorKind, Result};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, lookup_host};
use tokio_socks::tcp::Socks5Stream;

const MAX_RESPONSE: usize = 8192;

#[derive(Clone, Copy)]
enum Kind {
    Http,
    Socks5,
    Socks5h,
}

// same urls as the REST proxy, except https
#[derive(Clone)]
pub(crate) struct Proxy {
    kind: Kind,
    host: String,
    port: u16,
    auth: Option<(String, String)>,
}

fn invalid(message: &str) -> Error {
    Error::new(ErrorKind::InvalidInput, message.to_string())
}

impl Proxy {
    pub(crate) fn parse(url: &str) -> Result<Self> {
        let url = match url.contains("://") {
            true => url.to_string(),
            false => format!("http://{url}"),
        };
        let url = Url::parse(&url).map_err(|_| invalid("invalid proxy url"))?;
        let (kind, default_port) = match url.scheme() {
            "http" => (Kind::Http, 80),
            "socks5" => (Kind::Socks5, 1080),
            "socks5h" => (Kind::Socks5h, 1080),
            _ => return Err(invalid("websocket proxies are http, socks5 or socks5h")),
        };
        let host = url
            .host_str()
            .ok_or_else(|| invalid("proxy without host"))?;
        let decode = |s: &str| {
            percent_decode_str(s)
                .decode_utf8()
                .map(|s| s.into_owned())
                .map_err(|_| invalid("invalid proxy credentials"))
        };
        let auth = match url.username() {
            "" => None,
            user => Some((decode(user)?, decode(url.password().unwrap_or(""))?)),
        };
        Ok(Self {
            kind,
            host: host.trim_matches(['[', ']']).to_string(),
            port: url.port().unwrap_or(default_port),
            auth,
        })
    }

    pub(crate) async fn connect(&self, host: &str, port: u16) -> Result<TcpStream> {
        let proxy = (self.host.as_str(), self.port);
        match self.kind {
            Kind::Http => self.connect_http(host, port).await,
            Kind::Socks5h => self.connect_socks(proxy, (host, port)).await,
            Kind::Socks5 => {
                let target = lookup_host((host, port))
                    .await?
                    .next()
                    .ok_or_else(|| invalid("unknown host"))?;
                self.connect_socks(proxy, target).await
            }
        }
    }

    async fn connect_socks<'t>(
        &self,
        proxy: (&str, u16),
        target: impl tokio_socks::IntoTargetAddr<'t>,
    ) -> Result<TcpStream> {
        let stream = match &self.auth {
            Some((user, password)) => {
                Socks5Stream::connect_with_password(proxy, target, user, password).await
            }
            None => Socks5Stream::connect(proxy, target).await,
        };
        Ok(stream.map_err(Error::other)?.into_inner())
    }

    async fn connect_http(&self, host: &str, port: u16) -> Result<TcpStream> {
        let mut stream = TcpStream::connect((self.host.as_str(), self.port)).await?;
        let mut request = format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n");
        if let Some((user, password)) = &self.auth {
            let token = STANDARD.encode(format!("{user}:{password}"));
            request.push_str(&format!("Proxy-Authorization: Basic {token}\r\n"));
        }
        request.push_str("\r\n");
        stream.write_all(request.as_bytes()).await?;

        // byte by byte, what follows belongs to TLS
        let mut response = Vec::new();
        while !response.ends_with(b"\r\n\r\n") {
            if response.len() >= MAX_RESPONSE {
                return Err(Error::other("proxy response too long"));
            }
            response.push(stream.read_u8().await?);
        }
        let status = response.split(|b| *b == b' ').nth(1);
        if status != Some(b"200") {
            let status = String::from_utf8_lossy(status.unwrap_or(b"?"));
            return Err(Error::other(format!(
                "proxy refused the connection: {status}"
            )));
        }
        Ok(stream)
    }
}
