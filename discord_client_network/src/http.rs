use crate::tls;
use reqwest::ClientBuilder;
use rustls::pki_types::CertificateDer;

const STREAM_WINDOW: u32 = 2 * 1024 * 1024;
const CONNECTION_WINDOW: u32 = 5 * 1024 * 1024;
const MAX_HEADER_LIST_SIZE: u32 = 16384;

pub fn client_builder() -> ClientBuilder {
    client_builder_with_roots(&[]).expect("the built-in TLS configuration is valid")
}

pub fn client_builder_with_roots(
    extra_roots: &[CertificateDer<'static>],
) -> Result<ClientBuilder, rustls::Error> {
    Ok(reqwest::Client::builder()
        .tls_backend_preconfigured(tls::http_config(extra_roots)?)
        .http2_initial_stream_window_size(STREAM_WINDOW)
        .http2_initial_connection_window_size(CONNECTION_WINDOW)
        .http2_max_header_list_size(MAX_HEADER_LIST_SIZE))
}
