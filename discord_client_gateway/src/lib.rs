use std::error::Error;

pub mod events;
pub mod gateway;
pub(crate) mod utils;
pub(crate) mod zstd_stream;

type BoxedError = Box<dyn Error + Send + Sync>;
type BoxedResult<T> = Result<T, BoxedError>;
