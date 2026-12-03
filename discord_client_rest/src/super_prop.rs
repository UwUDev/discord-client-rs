use base64::{Engine as _, engine::general_purpose::STANDARD};
use discord_client_structs::structs::client::{ClientProfile, ClientSession};
use discord_client_utils::super_properties;

pub fn build_super_props(
    profile: &ClientProfile,
    session: &ClientSession,
    logged_in: bool,
) -> String {
    STANDARD.encode(super_properties(profile, session, logged_in).to_string())
}
