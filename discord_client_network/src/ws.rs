use crate::proxy::Proxy;
use crate::tls;
use rustls::ClientConfig;
use rustls::pki_types::CertificateDer;
use std::sync::Arc;
use tokio_tungstenite::tungstenite::{
    Error, client::IntoClientRequest, error::UrlError, handshake::client::Response, http::HeaderMap,
};
use tokio_tungstenite::{Connector, client_async_tls_with_config, connect_async_tls_with_config};

pub type WebSocket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

#[derive(Clone)]
pub struct WsClient {
    config: Arc<ClientConfig>,
    proxy: Option<Proxy>,
}

impl WsClient {
    pub fn new() -> Self {
        Self::with_roots(&[]).expect("the built-in TLS configuration is valid")
    }

    pub fn with_roots(extra_roots: &[CertificateDer<'static>]) -> Result<Self, rustls::Error> {
        Ok(Self {
            config: Arc::new(tls::ws_config(extra_roots)?),
            proxy: None,
        })
    }

    // http, socks5 or socks5h
    pub fn with_proxy(mut self, proxy: &str) -> std::io::Result<Self> {
        self.proxy = Some(Proxy::parse(proxy)?);
        Ok(self)
    }

    pub async fn connect(
        &self,
        url: &str,
        headers: HeaderMap,
    ) -> Result<(WebSocket, Response), Error> {
        let mut request = url.into_client_request()?;
        request.headers_mut().extend(headers);
        let connector = Some(Connector::Rustls(self.config.clone()));
        let Some(proxy) = &self.proxy else {
            return connect_async_tls_with_config(request, None, false, connector).await;
        };
        let uri = request.uri();
        let host = uri.host().ok_or(Error::Url(UrlError::NoHostName))?;
        let default_port = if uri.scheme_str() == Some("ws") {
            80
        } else {
            443
        };
        let port = uri.port_u16().unwrap_or(default_port);
        let stream = proxy.connect(host, port).await?;
        client_async_tls_with_config(request, stream, None, connector).await
    }
}

impl Default for WsClient {
    fn default() -> Self {
        Self::new()
    }
}
