use std::error::Error;
pub mod age_gate;
pub mod api;
mod bootstrap;
pub mod captcha;
pub mod image;
pub mod lenient;
pub mod mfa;
pub mod rate_limit;
pub mod remote_auth;
mod response;
pub mod rest;
pub mod sessionless;
pub mod structs;
pub mod super_prop;
mod transport;

type BoxedError = Box<dyn Error + Send + Sync>;
type BoxedResult<T> = Result<T, BoxedError>;

const MAX_ICON_SIZE: usize = 10 * 1024 * 1024;
