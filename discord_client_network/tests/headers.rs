use discord_client_network::cookies::Jar;
use discord_client_network::headers::{RestHeaders, gateway_headers};
use discord_client_network::reqwest::header::{HeaderMap, HeaderValue};
use discord_client_network::{http, ws::WsClient};
use std::sync::Arc;
use tokio::io::AsyncReadExt;
use tokio::net::TcpListener;

async fn read_head(listener: &TcpListener) -> String {
    let (mut stream, _) = listener.accept().await.unwrap();
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        head.push(stream.read_u8().await.unwrap());
    }
    String::from_utf8(head).unwrap()
}

fn names(head: &str) -> Vec<&str> {
    head.trim_end()
        .lines()
        .skip(1)
        .map(|l| l.split(':').next().unwrap())
        .collect()
}

// Phoenix order, merged from several requests
#[tokio::test]
async fn rest_order() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let jar = Arc::new(Jar::default());
    jar.add("a=1", &url.parse().unwrap());
    jar.add("b=2", &url.parse().unwrap());
    let client = http::client_builder()
        .no_proxy()
        .cookie_provider(jar.clone())
        .build()
        .unwrap();
    let mut extra = HeaderMap::new();
    extra.insert("x-context-properties", HeaderValue::from_static("ctx"));
    let headers = RestHeaders {
        extra,
        authorization: Some("token"),
        fingerprint: Some("fp"),
        user_agent: Some("custom UA"),
        super_properties: Some("sp"),
        locale: Some("en-US"),
        timezone: Some("Europe/Paris"),
        ..Default::default()
    }
    .build()
    .unwrap();

    let body = std::collections::HashMap::from([("ticket", "t")]);
    let task = tokio::spawn(async move {
        jar.send(client.post(url).headers(headers).json(&body))
            .await
    });
    let head = read_head(&listener).await;
    task.abort();

    assert_eq!(
        names(&head),
        [
            "authorization",
            "x-fingerprint",
            "user-agent",
            "x-super-properties",
            "accept-language",
            "x-discord-locale",
            "x-discord-timezone",
            "origin",
            "referer",
            "sec-fetch-dest",
            "sec-fetch-mode",
            "sec-fetch-site",
            "x-context-properties",
            "content-type",
            "cookie",
            "accept",
            "accept-encoding",
            "host",
            "content-length",
        ]
    );
    assert!(head.contains("\r\ncookie: a=1; b=2\r\n"));
    assert!(head.contains("\r\naccept-encoding: zstd,gzip,deflate,br\r\n"));
}

#[tokio::test]
async fn gateway_order() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}/", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let _ = WsClient::new()
            .connect(&url, gateway_headers("custom UA").unwrap())
            .await;
    });
    let head = read_head(&listener).await;
    task.abort();

    assert_eq!(
        names(&head),
        [
            "Host",
            "Connection",
            "Upgrade",
            "Sec-WebSocket-Version",
            "Sec-WebSocket-Key",
            "Origin",
            "user-agent",
        ]
    );
}
