use rustls::crypto::{CryptoProvider, aws_lc_rs};
use rustls::pki_types::CertificateDer;
use rustls::{ClientConfig, Error, RootCertStore};
use std::sync::Arc;

pub fn crypto_provider() -> CryptoProvider {
    use aws_lc_rs::{cipher_suite::*, kx_group::*};

    CryptoProvider {
        cipher_suites: vec![
            TLS13_AES_256_GCM_SHA384,
            TLS13_AES_128_GCM_SHA256,
            TLS13_CHACHA20_POLY1305_SHA256,
            TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384,
            TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256,
            TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256,
            TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384,
            TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256,
            TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256,
        ],
        // the hybrid post-quantum group is last in Phoenix
        kx_groups: vec![X25519, SECP256R1, SECP384R1, X25519MLKEM768],
        ..aws_lc_rs::default_provider()
    }
}

fn config(extra_roots: &[CertificateDer<'static>], alpn: &[&[u8]]) -> Result<ClientConfig, Error> {
    let mut roots = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    for cert in extra_roots {
        roots.add(cert.clone())?;
    }

    let mut config = ClientConfig::builder_with_provider(Arc::new(crypto_provider()))
        .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])?
        .with_root_certificates(roots)
        .with_no_client_auth();
    config.alpn_protocols = alpn.iter().map(|p| p.to_vec()).collect();
    config.cert_decompressors = Vec::new();
    Ok(config)
}

// ALPN h2 the http/1.1
pub fn http_config(extra_roots: &[CertificateDer<'static>]) -> Result<ClientConfig, Error> {
    config(extra_roots, &[b"h2", b"http/1.1"])
}

// no ALPN for WS
pub fn ws_config(extra_roots: &[CertificateDer<'static>]) -> Result<ClientConfig, Error> {
    config(extra_roots, &[])
}
