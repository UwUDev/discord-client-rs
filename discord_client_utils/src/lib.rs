use discord_client_network::headers::USER_AGENT;
use discord_client_structs::structs::client::{BuildNumbers, ClientSession};
use serde_json::{Map, Value, json};
use std::{env, fs};

pub const LOCALE: &str = "en-US";
pub const CLIENT_VERSION: &str = "0.0.120";
pub const ELECTRON_VERSION: &str = "42.7.1";
pub const CLIENT_BUILD_NUMBER: u32 = 678271;
pub const NATIVE_BUILD_NUMBER: u32 = 2208;

pub fn build_numbers() -> BuildNumbers {
    BuildNumbers::new(CLIENT_BUILD_NUMBER, Some(NATIVE_BUILD_NUMBER))
}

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
fn properties(build: &BuildNumbers, session: &ClientSession) -> Map<String, Value> {
    let Value::Object(map) = json!({
        "os": "Linux",
        "browser": "Discord Client",
        "release_channel": "stable",
        "client_version": CLIENT_VERSION,
        "os_version": os_version(),
        "os_version_is_release": true,
        "os_arch": "x64",
        "app_arch": "x64",
        "system_locale": LOCALE,
        "has_client_mods": false,
        "design_id": 4,
        "client_launch_id": session.client_launch_id.to_string(),
        "browser_user_agent": USER_AGENT,
        "browser_version": ELECTRON_VERSION,
        "window_manager": window_manager(),
        "distro": distro(),
        "runtime_environment": "appimage",
        "display_server": display_server(),
        "client_build_number": build.client_build_number,
        "native_build_number": build.native_build_number.unwrap_or(NATIVE_BUILD_NUMBER),
        "client_event_source": null,
        "launch_signature": session.launch_signature.to_string(),
    }) else {
        unreachable!()
    };
    map
}

pub fn super_properties(build: &BuildNumbers, session: &ClientSession, logged_in: bool) -> Value {
    let mut p = properties(build, session);
    if logged_in {
        p.insert(
            "client_heartbeat_session_id".into(),
            json!(session.client_heartbeat_session_id.to_string()),
        );
    }
    p.insert("client_app_state".into(), json!("focused"));
    Value::Object(p)
}

pub fn identify_properties(build: &BuildNumbers, session: &ClientSession) -> Value {
    let Value::Object(mut p) = super_properties(build, session, true) else {
        unreachable!()
    };
    p.insert("is_fast_connect".into(), json!(false));
    p.insert("gateway_connect_reasons".into(), json!("AppSkeleton"));
    Value::Object(p)
}
