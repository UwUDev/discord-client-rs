use crate::age_gate::{AGE_GATED_CODE, AgeGatedError};
use crate::bootstrap::build_client;
use crate::captcha::CaptchaRequiredError;
use crate::mfa::{MfaRequiredError, MfaVerificationRequest};
use crate::rate_limit::{RateLimitError, RateLimiter};
use crate::response::{parse_error_body, rate_limit_from_body};
use crate::rest::RequestProperties;
use crate::structs::context::ContextHeader;
use crate::{BoxedError, BoxedResult};
use discord_client_network::cookies::Jar;
use discord_client_network::reqwest::header::HeaderMap;
use discord_client_network::reqwest::{Client, Method, Response};
use log::{error, warn};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;

pub(crate) const API_BASE: &str = "https://discord.com/api/";
const MAX_IDLE_ROUTES: usize = 256;

pub(crate) struct ApiRequest<'a, B> {
    pub(crate) method: Method,
    pub(crate) api_version: u8,
    pub(crate) path: &'a str,
    pub(crate) query: Option<HashMap<String, String>>,
    pub(crate) body: Option<B>,
    pub(crate) headers: HeaderMap,
}

// shared by the two REST clients
pub(crate) struct Transport {
    pub(crate) client: Client,
    pub(crate) cookie_jar: Arc<Jar>,
    logged_in: bool,
    global_rate_limiter: RateLimiter,
    route_rate_limiters: Mutex<HashMap<String, RateLimiter>>,
}

impl Transport {
    pub(crate) fn new(proxy: Option<&str>, logged_in: bool) -> BoxedResult<Self> {
        let (client, cookie_jar) = build_client(proxy)?;
        Ok(Self {
            client,
            cookie_jar,
            logged_in,
            global_rate_limiter: RateLimiter::new(),
            route_rate_limiters: Mutex::new(HashMap::new()),
        })
    }

    pub(crate) async fn request<T, B>(&self, request: ApiRequest<'_, B>) -> BoxedResult<T>
    where
        T: DeserializeOwned + Default,
        B: Serialize,
    {
        loop {
            self.global_rate_limiter.wait_if_needed().await;

            let route_limiter = self.get_route_limiter(request.path).await;
            route_limiter.wait_if_needed().await;

            let result = {
                let _route_lock = route_limiter.route_mutex.lock().await;
                self.send(&request).await
            };

            let error = match result {
                Ok(response) => return Ok(response),
                Err(error) => error,
            };
            let Some(rate_limit) = error.downcast_ref::<RateLimitError>() else {
                return Err(error);
            };

            let retry_after = rate_limit.retry_after;
            let (limiter, name) = match rate_limit.global {
                true => (&self.global_rate_limiter, "global"),
                false => (&route_limiter, request.path),
            };
            limiter.update(retry_after).await;
            warn!(
                "Rate limited [{}]! Retrying after {:.2} seconds",
                name,
                retry_after.as_secs_f64()
            );
        }
    }

    async fn get_route_limiter(&self, route: &str) -> RateLimiter {
        let mut limiters = self.route_rate_limiters.lock().await;
        if let Some(limiter) = limiters.get(route) {
            limiter.clone()
        } else {
            if limiters.len() >= MAX_IDLE_ROUTES {
                limiters.retain(|_, limiter| limiter.in_use());
            }
            let limiter = RateLimiter::new();
            limiters.insert(route.to_string(), limiter.clone());
            limiter
        }
    }

    async fn send<T, B>(&self, request: &ApiRequest<'_, B>) -> BoxedResult<T>
    where
        T: DeserializeOwned + Default,
        B: Serialize,
    {
        let mut url = format!("{}v{}/{}", API_BASE, request.api_version, request.path);
        if let Some(query) = &request.query {
            let query_string = query
                .iter()
                .map(|(k, v)| format!("{}={}", k, v))
                .collect::<Vec<String>>()
                .join("&");
            url.push_str(&format!("?{}", query_string));
        }

        let mut builder = self
            .client
            .request(request.method.clone(), &url)
            .headers(request.headers.clone());
        if let Some(body) = &request.body {
            builder = builder
                .header("Content-Type", "application/json")
                .json(body);
        }

        let resp = self
            .cookie_jar
            .send(builder)
            .await
            .map_err(|e| Box::new(e) as BoxedError)?;

        self.handle_response(resp, &url).await
    }

    async fn handle_response<T: DeserializeOwned + Default>(
        &self,
        resp: Response,
        url: &str,
    ) -> BoxedResult<T> {
        match resp.status().as_u16() {
            204 => return Ok(T::default()),
            200..=299 => (),
            429 => {
                let bytes = resp.bytes().await?;
                return Err(Box::new(rate_limit_from_body(&bytes, url)));
            }
            400 => {
                let bytes = resp.bytes().await?;
                let resp_json = parse_error_body(&bytes, 400, url)?;

                if resp_json["captcha_sitekey"].is_string() {
                    let captcha = serde_json::from_value::<CaptchaRequiredError>(resp_json)
                        .map_err(|e| Box::new(e) as BoxedError)?;
                    return Err(Box::new(captcha));
                }

                error!("Bad request to {}: {}", url, resp_json.to_string());
                return Err("Bad request".into());
            }
            401 if self.logged_in => {
                let bytes = resp.bytes().await?;
                return Err(unauthorized(&bytes, url));
            }
            code => {
                let body = resp.text().await?;
                if code == 403
                    && self.logged_in
                    && let Some(age_gated) = age_gated(&body)
                {
                    return Err(Box::new(age_gated));
                }
                let msg = format!("Request to {} failed with code {}: {}", url, code, body);
                return Err(msg.into());
            }
        }

        let bytes = resp.bytes().await?;
        if bytes.is_empty() {
            Ok(T::default())
        } else {
            serde_json::from_slice(&bytes).map_err(Into::into)
        }
    }
}

// MFA needed or invalid token
fn unauthorized(bytes: &[u8], url: &str) -> BoxedError {
    let json = match parse_error_body(bytes, 401, url) {
        Ok(json) => json,
        Err(e) => return e,
    };
    if json["code"].as_i64() != Some(60003) {
        return "Invalid token".into();
    }
    match serde_json::from_value::<MfaVerificationRequest>(json["mfa"].clone()) {
        Ok(verification_request) => Box::new(MfaRequiredError {
            verification_request,
        }),
        Err(e) => Box::new(e),
    }
}

fn age_gated(body: &str) -> Option<AgeGatedError> {
    let json: serde_json::Value = serde_json::from_str(body).ok()?;
    (json["code"].as_i64() == Some(AGE_GATED_CODE)).then(|| AgeGatedError {
        message: json["message"].as_str().unwrap_or_default().to_string(),
        code: AGE_GATED_CODE,
    })
}

// headers that only some requests have
pub(crate) fn extra_headers(properties: Option<RequestProperties>) -> BoxedResult<HeaderMap> {
    let mut extra = HeaderMap::new();
    if let Some(properties) = properties {
        if let Some(context) = properties.context {
            extra.insert("x-context-properties", context.get_header_value().parse()?);
        }
        if let Some(solved_captcha) = properties.solved_captcha {
            solved_captcha.add_headers(&mut extra);
        }
    }
    Ok(extra)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn forgets_idle_routes() {
        let transport = Transport::new(None, true).unwrap();
        let limited = transport.get_route_limiter("limited").await;
        limited.update(Duration::from_secs(60)).await;
        drop(limited);
        let held = transport.get_route_limiter("held").await;
        for i in 0..10_000 {
            transport.get_route_limiter(&format!("messages/{i}")).await;
        }
        let limiters = transport.route_rate_limiters.lock().await;
        assert!(limiters.len() <= MAX_IDLE_ROUTES);
        assert!(limiters.contains_key("limited"));
        assert!(Arc::ptr_eq(
            &limiters["held"].route_mutex,
            &held.route_mutex
        ));
    }
}
