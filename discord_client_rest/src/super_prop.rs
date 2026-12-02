use base64::{Engine as _, engine::general_purpose::STANDARD};
use discord_client_structs::structs::client::{BuildNumbers, ClientSession};
use discord_client_utils::phoenix::super_properties;

pub fn build_super_props(build: &BuildNumbers, session: &ClientSession, logged_in: bool) -> String {
    STANDARD.encode(super_properties(build, session, logged_in).to_string())
}
