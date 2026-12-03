use std::error::Error;

pub(crate) mod client_state;
pub mod events;
pub mod gateway;
pub(crate) mod payloads;
pub(crate) mod settings;
pub mod subscriptions;
pub(crate) mod zstd_stream;

type BoxedError = Box<dyn Error + Send + Sync>;
type BoxedResult<T> = Result<T, BoxedError>;
