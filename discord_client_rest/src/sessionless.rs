use crate::BoxedResult;
use crate::api::sessionless::experiments::SessionlessExperimentsRest;
use crate::api::sessionless::invite::SessionlessInviteRest;
use crate::bootstrap::DEFAULT_API_VERSION;
use crate::remote_auth::RemoteAuth;
use crate::rest::RequestProperties;
use crate::super_prop::build_super_props;
use crate::transport::{ApiRequest, Transport, extra_headers};
use discord_client_network::headers::RestHeaders;
use discord_client_network::reqwest::header::HeaderMap;
use discord_client_network::reqwest::{Client, Method};
use discord_client_structs::structs::client::{ClientProfile, ClientSession};
use discord_client_utils::LOCALE;
use iana_time_zone::get_timezone;
use log::warn;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::HashMap;
use tokio::sync::Mutex;

pub struct SessionlessClient {
    transport: Transport,
    pub api_version: u8,
    timezone: String,
    pub profile: ClientProfile,
    client_session: ClientSession,
    fingerprint: Mutex<Option<String>>,
    pub(crate) proxy: Option<String>,
}

impl SessionlessClient {
    pub fn client_session(&self) -> &ClientSession {
        &self.client_session
    }

    pub async fn connect(
        custom_api_version: Option<u8>,
        custom_profile: Option<ClientProfile>,
        client_session: Option<ClientSession>,
        fingerprint: Option<String>,
        proxy: Option<String>,
        auto_fingerprint: bool,
    ) -> BoxedResult<Self> {
        let profile = custom_profile.unwrap_or_default();

        let transport = Transport::new(proxy.as_deref(), false)?;

        let timezone = get_timezone().unwrap_or("America/New_York".to_string());
        let client_session =
            client_session.unwrap_or_else(|| ClientSession::with_profile(&profile));

        let client = Self {
            transport,
            api_version: custom_api_version.unwrap_or(DEFAULT_API_VERSION),
            timezone,
            profile,
            client_session,
            fingerprint: Mutex::new(fingerprint),
            proxy,
        };

        if auto_fingerprint && client.fingerprint().await.is_none() {
            if let Err(e) = client.experiments().get_assignments(false).await {
                warn!(
                    "failed to obtain a fingerprint (continuing without one): {}",
                    e
                );
            }
        }

        Ok(client)
    }

    pub fn experiments(&self) -> SessionlessExperimentsRest<'_> {
        SessionlessExperimentsRest { client: self }
    }

    pub fn invite(&self) -> SessionlessInviteRest<'_> {
        SessionlessInviteRest { client: self }
    }

    pub async fn remote_auth(&self) -> BoxedResult<RemoteAuth<'_>> {
        RemoteAuth::connect(self).await
    }

    pub async fn fingerprint(&self) -> Option<String> {
        self.fingerprint.lock().await.clone()
    }

    pub async fn set_fingerprint(&self, fingerprint: Option<String>) {
        *self.fingerprint.lock().await = fingerprint;
    }

    pub async fn get<T: DeserializeOwned + Default + Send>(
        &self,
        path: &str,
        query: Option<HashMap<String, String>>,
        req_properties: Option<RequestProperties>,
    ) -> BoxedResult<T> {
        self.request::<T, ()>(Method::GET, path, query, None, req_properties)
            .await
    }

    pub async fn post<T, B: Clone>(
        &self,
        path: &str,
        body: Option<B>,
        req_properties: Option<RequestProperties>,
    ) -> BoxedResult<T>
    where
        T: DeserializeOwned + Default + Send,
        B: Serialize + Send + Sync,
    {
        self.request(Method::POST, path, None, body, req_properties)
            .await
    }

    async fn request<T, B>(
        &self,
        method: Method,
        path: &str,
        query: Option<HashMap<String, String>>,
        body: Option<B>,
        req_properties: Option<RequestProperties>,
    ) -> BoxedResult<T>
    where
        T: DeserializeOwned + Default + Send,
        B: Serialize + Send + Sync + Clone,
    {
        self.transport
            .request(ApiRequest {
                method,
                api_version: self.api_version,
                path,
                query,
                body,
                headers: self.build_headers(req_properties).await?,
            })
            .await
    }

    async fn build_headers(
        &self,
        req_properties: Option<RequestProperties>,
    ) -> BoxedResult<HeaderMap> {
        let super_props = build_super_props(&self.profile, &self.client_session, false);
        let fingerprint = self.fingerprint().await;
        Ok(RestHeaders {
            fingerprint: fingerprint.as_deref(),
            extra: extra_headers(req_properties)?,
            super_properties: Some(&super_props),
            user_agent: Some(&self.profile.user_agent),
            locale: Some(LOCALE),
            timezone: Some(&self.timezone),
            ..Default::default()
        }
        .build()?)
    }

    pub fn get_http_client(&self) -> &Client {
        &self.transport.client
    }
}
