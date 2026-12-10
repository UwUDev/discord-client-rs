use serde::{Deserialize, Serialize};
use std::error::Error;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

// constants of one Phoenix build, same names as build_info.json of phoenix-extractor
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientProfile {
    pub user_agent: String,
    pub client_version: String,
    pub electron_version: String,
    pub release_channel: String,
    pub design_id: u32,
    pub client_build_number: u32,
    // newer builds do not send it
    #[serde(default)]
    pub native_build_number: Option<u32>,
    pub capabilities: u32,
    // bits that are always 0
    #[serde(with = "hex_mask")]
    pub launch_signature_mask: u128,
}

impl Default for ClientProfile {
    fn default() -> Self {
        Self {
            user_agent: "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) discord/0.0.120 Chrome/152.0.7977.169 Electron/44.12.0 Safari/537.36".to_string(),
            client_version: "0.0.120".to_string(),
            electron_version: "44.12.0".to_string(),
            release_channel: "stable".to_string(),
            design_id: 4,
            client_build_number: 687742,
            native_build_number: None,
            capabilities: 1767421,
            launch_signature_mask: 0x0080_1010_0810_0800_2081_0040_0100_0800,
        }
    }
}

impl ClientProfile {
    // all.json or build_info.json
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        let mut value: serde_json::Value = serde_json::from_str(json)?;
        match value.get_mut("build_info") {
            Some(build_info) => serde_json::from_value(build_info.take()),
            None => serde_json::from_value(value),
        }
    }

    pub fn from_file(path: impl AsRef<Path>) -> Result<Self, Box<dyn Error + Send + Sync>> {
        Ok(Self::from_json(&std::fs::read_to_string(path)?)?)
    }
}

mod hex_mask {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(mask: &u128, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format!("0x{mask:032x}"))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u128, D::Error> {
        let text = String::deserialize(d)?;
        u128::from_str_radix(text.trim_start_matches("0x"), 16).map_err(D::Error::custom)
    }
}

fn generate_launch_signature(mask: u128) -> uuid::Uuid {
    uuid::Uuid::from_u128(uuid::Uuid::new_v4().as_u128() & !mask)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppState {
    Focused,
    Unfocused,
}

impl AppState {
    pub fn as_str(self) -> &'static str {
        match self {
            AppState::Focused => "focused",
            AppState::Unfocused => "unfocused",
        }
    }
}

// clones share the same app state
#[derive(Debug, Clone)]
pub struct ClientSession {
    pub client_launch_id: uuid::Uuid,
    pub client_heartbeat_session_id: uuid::Uuid,
    pub launch_signature: uuid::Uuid,
    pub heartbeat_started_at: chrono::DateTime<chrono::Utc>,
    pub heartbeat_expiry: chrono::DateTime<chrono::Utc>,
    unfocused: Arc<AtomicBool>,
}

impl ClientSession {
    pub fn new() -> Self {
        Self::with_profile(&ClientProfile::default())
    }

    pub fn with_profile(profile: &ClientProfile) -> Self {
        let now = chrono::Utc::now();
        Self {
            client_launch_id: uuid::Uuid::new_v4(),
            client_heartbeat_session_id: uuid::Uuid::new_v4(),
            launch_signature: generate_launch_signature(profile.launch_signature_mask),
            heartbeat_started_at: now,
            heartbeat_expiry: now + chrono::Duration::minutes(30),
            unfocused: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn app_state(&self) -> AppState {
        if self.unfocused.load(Ordering::Relaxed) {
            AppState::Unfocused
        } else {
            AppState::Focused
        }
    }

    pub fn set_app_state(&self, state: AppState) {
        self.unfocused
            .store(state == AppState::Unfocused, Ordering::Relaxed);
    }

    pub fn refresh_heartbeat(&mut self) {
        self.client_heartbeat_session_id = uuid::Uuid::new_v4();
        let now = chrono::Utc::now();
        self.heartbeat_started_at = now;
        self.heartbeat_expiry = now + chrono::Duration::minutes(30);
    }
}

impl Default for ClientSession {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_signature_has_no_mod_bits() {
        for _ in 0..256 {
            let signature = ClientSession::new().launch_signature;
            let mask = ClientProfile::default().launch_signature_mask;
            assert_eq!(signature.as_u128() & mask, 0);
            assert_eq!(signature.get_version_num(), 4);
        }
    }

    #[test]
    fn profile_reads_both_files() {
        let profile = ClientProfile {
            client_build_number: 1,
            launch_signature_mask: 0xff,
            ..Default::default()
        };
        let build_info = serde_json::to_string(&profile).unwrap();
        let all = format!(r#"{{"build_info":{build_info},"rest_requests":[]}}"#);
        assert_eq!(ClientProfile::from_json(&build_info).unwrap(), profile);
        assert_eq!(ClientProfile::from_json(&all).unwrap(), profile);
        assert!(ClientProfile::from_json("{}").is_err());

        let session = ClientSession::with_profile(&profile);
        assert_eq!(session.launch_signature.as_u128() & 0xff, 0);
    }

    #[test]
    fn app_state_is_shared_by_clones() {
        let session = ClientSession::new();
        let clone = session.clone();
        assert_eq!(clone.app_state(), AppState::Focused);
        session.set_app_state(AppState::Unfocused);
        assert_eq!(clone.app_state(), AppState::Unfocused);
    }
}
