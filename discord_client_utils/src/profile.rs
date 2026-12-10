use discord_client_network::{fingerprint, http, reqwest::Proxy};
use discord_client_structs::structs::client::ClientProfile;
use serde_json::Value;
use std::error::Error;
use std::time::Duration;

type BoxedError = Box<dyn Error + Send + Sync>;

const PROFILES_URL: &str =
    "https://raw.githubusercontent.com/UwUDev/phoenix-extractor/refs/heads/master/builds";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Channel {
    #[default]
    Stable,
    Ptb,
    Canary,
    Development,
}

impl Channel {
    pub fn as_str(self) -> &'static str {
        match self {
            Channel::Stable => "stable",
            Channel::Ptb => "ptb",
            Channel::Canary => "canary",
            Channel::Development => "development",
        }
    }
}

pub fn latest_linux_profile_url(channel: Channel) -> String {
    format!(
        "{PROFILES_URL}/latest-{}-linux-x64/all.json",
        channel.as_str()
    )
}

pub async fn fetch_latest_linux_profile(
    channel: Channel,
    proxy: Option<&str>,
) -> Result<ClientProfile, BoxedError> {
    fetch_profile(&latest_linux_profile_url(channel), proxy).await
}

// url of an all.json from phoenix-extractor
pub async fn fetch_profile(url: &str, proxy: Option<&str>) -> Result<ClientProfile, BoxedError> {
    let mut builder = http::client_builder().timeout(Duration::from_secs(30));
    if let Some(proxy) = proxy {
        builder = builder.proxy(Proxy::all(proxy)?);
    }
    let response = builder.build()?.get(url).send().await?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("profile download failed: {status}").into());
    }
    profile_from_all_json(&response.text().await?)
}

// a new user agent with the old TLS or HTTP/2 fingerprint would stand out
pub fn profile_from_all_json(json: &str) -> Result<ClientProfile, BoxedError> {
    let all: Value = serde_json::from_str(json)?;
    let expected = [
        (
            &all["tls_fingerprints"]["rest"]["ja4"],
            fingerprint::JA4_REST,
        ),
        (
            &all["tls_fingerprints"]["gateway_websocket"]["ja4"],
            fingerprint::JA4_GATEWAY,
        ),
        (
            &all["http2_fingerprint"]["akamai"],
            fingerprint::HTTP2_AKAMAI,
        ),
    ];
    for (found, lib) in expected {
        let Some(found) = found.as_str() else {
            return Err("not an all.json, fingerprints are missing".into());
        };
        if found != lib {
            return Err(format!(
                "this Phoenix build changed its network fingerprint ({found} instead of {lib}), update the lib"
            )
            .into());
        }
    }
    Ok(ClientProfile::from_json(json)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_json(ja4_rest: &str) -> String {
        let build_info = serde_json::to_value(ClientProfile {
            native_build_number: Some(1),
            ..Default::default()
        })
        .unwrap();
        serde_json::json!({
            "build_info": build_info,
            "tls_fingerprints": {
                "rest": {"ja4": ja4_rest},
                "gateway_websocket": {"ja4": fingerprint::JA4_GATEWAY},
            },
            "http2_fingerprint": {"akamai": fingerprint::HTTP2_AKAMAI},
        })
        .to_string()
    }

    #[test]
    fn same_fingerprint_gives_the_profile() {
        let profile = profile_from_all_json(&all_json(fingerprint::JA4_REST)).unwrap();
        assert_eq!(profile.native_build_number, Some(1));
    }

    #[test]
    fn other_fingerprint_is_refused() {
        let error =
            profile_from_all_json(&all_json("t13d1516h2_aaaaaaaaaaaa_bbbbbbbbbbbb")).unwrap_err();
        assert!(error.to_string().contains("update the lib"));
    }

    #[test]
    fn build_info_alone_is_refused() {
        let build_info = serde_json::to_string(&ClientProfile::default()).unwrap();
        assert!(profile_from_all_json(&build_info).is_err());
    }

    #[test]
    fn url_names_the_channel() {
        assert!(
            latest_linux_profile_url(Channel::Canary)
                .ends_with("/latest-canary-linux-x64/all.json")
        );
        assert!(latest_linux_profile_url(Channel::default()).contains("/latest-stable-linux-x64/"));
    }

    #[test]
    fn build_without_native_number_is_read() {
        let mut all: Value = serde_json::from_str(&all_json(fingerprint::JA4_REST)).unwrap();
        all["build_info"]
            .as_object_mut()
            .unwrap()
            .remove("native_build_number");
        let profile = profile_from_all_json(&all.to_string()).unwrap();
        assert_eq!(profile.native_build_number, None);
    }
}
