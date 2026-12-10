use discord_client_structs::structs::client::{ClientProfile, ClientSession};
use serde_json::{Map, Value, json};
use std::{env, fs};

mod profile;
pub use profile::*;

pub const LOCALE: &str = "en-US";

fn os_version() -> String {
    fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|v| v.trim().to_string())
        .unwrap_or_else(|_| "6.8.0-60-generic".to_string())
}

fn distro() -> String {
    fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|f| {
            f.lines()
                .find_map(|l| l.strip_prefix("NAME="))
                .map(|v| v.trim_matches('"').to_string())
        })
        .unwrap_or_else(|| "Ubuntu".to_string())
}

fn window_manager() -> String {
    let var = |name| env::var(name).unwrap_or_else(|_| "unknown".to_string());
    format!("{},{}", var("XDG_CURRENT_DESKTOP"), var("DESKTOP_SESSION"))
}

fn display_server() -> &'static str {
    match env::var("XDG_SESSION_TYPE").as_deref() {
        Ok("x11") => "x11",
        _ => "wayland",
    }
}

// order matters
fn properties(profile: &ClientProfile, session: &ClientSession) -> Map<String, Value> {
    let Value::Object(map) = json!({
        "os": "Linux",
        "browser": "Discord Client",
        "release_channel": profile.release_channel,
        "client_version": profile.client_version,
        "os_version": os_version(),
        "os_version_is_release": true,
        "os_arch": "x64",
        "app_arch": "x64",
        "system_locale": LOCALE,
        "has_client_mods": false,
        "design_id": profile.design_id,
        "client_launch_id": session.client_launch_id.to_string(),
        "browser_user_agent": profile.user_agent,
        "browser_version": profile.electron_version,
        "window_manager": window_manager(),
        "distro": distro(),
        "runtime_environment": "appimage",
        "display_server": display_server(),
        "client_build_number": profile.client_build_number,
        "client_event_source": null,
        "launch_signature": session.launch_signature.to_string(),
    }) else {
        unreachable!()
    };
    // sits after client_build_number, only when the build sends it
    let mut out = Map::new();
    for (key, value) in map {
        let after = key == "client_build_number";
        out.insert(key, value);
        if let (true, Some(native)) = (after, profile.native_build_number) {
            out.insert("native_build_number".into(), json!(native));
        }
    }
    out
}

pub fn super_properties(
    profile: &ClientProfile,
    session: &ClientSession,
    logged_in: bool,
) -> Value {
    let mut p = properties(profile, session);
    if logged_in {
        p.insert(
            "client_heartbeat_session_id".into(),
            json!(session.client_heartbeat_session_id.to_string()),
        );
    }
    p.insert(
        "client_app_state".into(),
        json!(session.app_state().as_str()),
    );
    Value::Object(p)
}

pub fn identify_properties(profile: &ClientProfile, session: &ClientSession) -> Value {
    let Value::Object(mut p) = super_properties(profile, session, true) else {
        unreachable!()
    };
    p.insert("is_fast_connect".into(), json!(false));
    p.insert("gateway_connect_reasons".into(), json!("AppSkeleton"));
    Value::Object(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use discord_client_structs::structs::client::AppState;

    #[test]
    fn app_state_changes_super_properties() {
        let profile = ClientProfile::default();
        let session = ClientSession::with_profile(&profile);
        let rest_copy = session.clone();
        assert_eq!(
            super_properties(&profile, &rest_copy, true)["client_app_state"],
            "focused"
        );
        session.set_app_state(AppState::Unfocused);
        assert_eq!(
            super_properties(&profile, &rest_copy, false)["client_app_state"],
            "unfocused"
        );
        assert_eq!(
            identify_properties(&profile, &rest_copy)["client_app_state"],
            "unfocused"
        );
    }
}
