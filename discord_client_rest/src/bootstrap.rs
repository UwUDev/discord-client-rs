use crate::BoxedResult;
use discord_client_network::cookies::Jar;
use discord_client_network::http;
use discord_client_network::reqwest::{Client, Proxy, redirect};
use std::sync::Arc;
use std::time::Duration;

pub(crate) const DEFAULT_API_VERSION: u8 = 9;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

pub(crate) fn build_client(proxy: Option<&str>) -> BoxedResult<(Client, Arc<Jar>)> {
    let cookie_jar = Arc::new(Jar::default());
    let mut builder = http::client_builder()
        .cookie_provider(cookie_jar.clone())
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(REQUEST_TIMEOUT);

    if let Some(proxy) = proxy {
        builder = builder.proxy(Proxy::all(proxy)?);
    }

    Ok((builder.build()?, cookie_jar))
}

pub(crate) fn build_bot_client(proxy: Option<&str>) -> BoxedResult<Client> {
    let mut builder = http::client_builder()
        .redirect(redirect::Policy::none())
        .user_agent(concat!(
            "DiscordBot (",
            env!("CARGO_PKG_REPOSITORY"),
            ", ",
            env!("CARGO_PKG_VERSION"),
            ")"
        ))
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(REQUEST_TIMEOUT);

    if let Some(proxy) = proxy {
        builder = builder.proxy(Proxy::all(proxy)?);
    }

    Ok(builder.build()?)
}
