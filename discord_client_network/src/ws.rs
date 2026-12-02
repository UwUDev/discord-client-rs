use crate::tls;
use rustls::ClientConfig;
use rustls::pki_types::CertificateDer;
use std::sync::Arc;
use tokio_tungstenite::tungstenite::{
    Error, client::IntoClientRequest, handshake::client::Response, http::HeaderMap,
};
use tokio_tungstenite::{Connector, connect_async_tls_with_config};

pub type WebSocket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

#[derive(Clone)]
pub struct WsClient {
    config: Arc<ClientConfig>,
}

impl WsClient {
    pub fn new() -> Self {
        Self::with_roots(&[]).expect("the built-in TLS configuration is valid")
    }

    pub fn with_roots(extra_roots: &[CertificateDer<'static>]) -> Result<Self, rustls::Error> {
        Ok(Self {
            config: Arc::new(tls::ws_config(extra_roots)?),
        })
    }

    pub async fn connect(
        &self,
        url: &str,
        headers: HeaderMap,
    ) -> Result<(WebSocket, Response), Error> {
        let mut request = url.into_client_request()?;
        request.headers_mut().extend(headers);
        connect_async_tls_with_config(
            request,
            None,
            false,
            Some(Connector::Rustls(self.config.clone())),
        )
        .await
    }
}

impl Default for WsClient {
    fn default() -> Self {
        Self::new()
    }
}
