use crate::api::application::ApplicationRest;
use crate::api::auth::AuthRest;
use crate::api::automod::AutomodRest;
use crate::api::billing::BillingRest;
use crate::api::collectibles::CollectiblesRest;
use crate::api::discovery::DiscoveryRest;
use crate::api::dm::DmRest;
use crate::api::emoji::EmojiRest;
use crate::api::entitlement::EntitlementRest;
use crate::api::family_center::FamilyCenterRest;
use crate::api::group::GroupRest;
use crate::api::guild::GuildRest;
use crate::api::guild_template::GuildTemplateRest;
use crate::api::integration::IntegrationRest;
use crate::api::invite::InviteRest;
use crate::api::message::MessageRest;
use crate::api::notification_center::NotificationCenterRest;
use crate::api::premium_referral::PremiumReferralRest;
use crate::api::presence::PresenceRest;
use crate::api::promotion::PromotionRest;
use crate::api::quests::QuestsRest;
use crate::api::relationship::RelationshipRest;
use crate::api::safety_hub::SafetyHubRest;
use crate::api::scheduled_event::ScheduledEventRest;
use crate::api::science::ScienceRest;
use crate::api::self_user::SelfUserRest;
use crate::api::soundboard::SoundboardRest;
use crate::api::stage::StageRest;
use crate::api::sticker::StickerRest;
use crate::api::store::StoreRest;
use crate::api::user::UserRest;
use crate::api::voice::VoiceRest;
use crate::api::webhook::WebhookRest;
use crate::bootstrap::DEFAULT_API_VERSION;
use crate::captcha::SolvedCaptcha;
use crate::structs::context::Context;
use crate::super_prop::build_super_props;
use crate::transport::{API_BASE, ApiRequest, Transport, extra_headers};
use crate::{BoxedError, BoxedResult};
use derive_builder::Builder;
use discord_client_network::cookies::Jar;
use discord_client_network::headers::RestHeaders;
use discord_client_network::reqwest::header::HeaderMap;
use discord_client_network::reqwest::{Client, Method};
use discord_client_structs::parser::parse_id_from_token;
use discord_client_structs::structs::application::ApplicationCommandIndex;
use discord_client_structs::structs::client::{ClientProfile, ClientSession};
use discord_client_utils::LOCALE;
use iana_time_zone::get_timezone;
use log::error;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;

pub struct RestClient {
    authorization: String,
    pub user_id: u64,
    transport: Transport,
    pub api_version: u8,
    pub application_command_index: Option<ApplicationCommandIndex>,
    timezone: String,
    pub profile: ClientProfile,
    client_session: ClientSession,
    analytics_token: Mutex<Option<String>>,
}

impl RestClient {
    pub fn locale(&self) -> &str {
        LOCALE
    }

    pub async fn connect(
        token: String,
        custom_api_version: Option<u8>,
        custom_profile: Option<ClientProfile>,
        client_session: Option<ClientSession>,
        proxy: Option<String>,
    ) -> BoxedResult<Self> {
        let user_id = parse_id_from_token(&token).map_err(|_| BoxedError::from("Invalid token"))?;
        let profile = custom_profile.unwrap_or_default();
        let api_version = custom_api_version.unwrap_or(DEFAULT_API_VERSION);
        let transport = Transport::new(proxy.as_deref(), true)?;

        let timezone = get_timezone().unwrap_or("America/New_York".to_string());
        let client_session =
            client_session.unwrap_or_else(|| ClientSession::with_profile(&profile));

        let super_props = build_super_props(&profile, &client_session, true);
        let user_headers = RestHeaders {
            authorization: Some(&token),
            super_properties: Some(&super_props),
            user_agent: Some(&profile.user_agent),
            locale: Some(LOCALE),
            timezone: Some(&timezone),
            ..Default::default()
        }
        .build()?;

        // get experiments cookies
        // todo: parse assignments
        let request = transport
            .client
            .get(format!(
                "{}v{}/experiments?with_guild_experiments=true",
                API_BASE, api_version
            ))
            .headers(user_headers.clone());
        let resp = transport.cookie_jar.send(request).await?;
        let code = resp.status().as_u16();
        if code == 401 {
            return Err(Box::from("Invalid token"));
        }
        if code != 200 {
            return Err(Box::from(format!(
                "Failed to fetch experiments, response code: {}",
                code
            )));
        }
        let _ = resp.text().await?; // ignore the response
        // get application command index
        let request = transport
            .client
            .get(format!(
                "{}v{}/users/@me/application-command-index",
                API_BASE, api_version
            ))
            .headers(user_headers);
        let resp = transport.cookie_jar.send(request).await?;

        let code = resp.status().as_u16();
        if code == 401 {
            return Err(Box::from("Invalid token"));
        }
        if code != 200 {
            return Err(Box::from(format!(
                "Failed to fetch application command index, response code: {}",
                code
            )));
        }

        let application_command_index = match resp.json::<ApplicationCommandIndex>().await {
            Ok(index) => Some(index),
            Err(e) => {
                error!("Failed to parse application command index: {}", e);
                None
            }
        };

        Ok(Self {
            authorization: token,
            user_id,
            transport,
            api_version,
            application_command_index,
            timezone,
            profile,
            client_session,
            analytics_token: Mutex::new(None),
        })
    }

    pub fn message(&self, channel_id: u64) -> MessageRest<'_> {
        MessageRest {
            channel_id,
            client: self,
        }
    }

    pub fn guild(&self, guild_id: Option<u64>) -> GuildRest<'_> {
        GuildRest {
            guild_id,
            client: self,
        }
    }

    pub fn dm(&self) -> DmRest<'_> {
        DmRest { client: self }
    }

    pub fn group(&self) -> GroupRest<'_> {
        GroupRest { client: self }
    }

    pub fn self_user(&self) -> SelfUserRest<'_> {
        SelfUserRest { client: self }
    }

    pub fn auth(&self) -> AuthRest<'_> {
        AuthRest { client: self }
    }

    pub fn invite(&self) -> InviteRest<'_> {
        InviteRest { client: self }
    }

    pub fn user(&self) -> UserRest<'_> {
        UserRest { client: self }
    }

    pub fn science(&self) -> ScienceRest<'_> {
        ScienceRest { client: self }
    }

    pub(crate) fn analytics_token(&self) -> &Mutex<Option<String>> {
        &self.analytics_token
    }

    pub fn relationship(&self) -> RelationshipRest<'_> {
        RelationshipRest { client: self }
    }

    pub fn emoji(&self, guild_id: u64) -> EmojiRest<'_> {
        EmojiRest {
            guild_id,
            client: self,
        }
    }

    pub fn sticker(&self) -> StickerRest<'_> {
        StickerRest { client: self }
    }

    pub fn voice(&self) -> VoiceRest<'_> {
        VoiceRest { client: self }
    }

    pub fn automod(&self, guild_id: u64) -> AutomodRest<'_> {
        AutomodRest {
            guild_id,
            client: self,
        }
    }

    pub fn scheduled_event(&self, guild_id: u64) -> ScheduledEventRest<'_> {
        ScheduledEventRest {
            guild_id,
            client: self,
        }
    }

    pub fn stage(&self) -> StageRest<'_> {
        StageRest { client: self }
    }

    pub fn soundboard(&self) -> SoundboardRest<'_> {
        SoundboardRest { client: self }
    }

    pub fn webhook(&self) -> WebhookRest<'_> {
        WebhookRest { client: self }
    }

    pub fn integration(&self) -> IntegrationRest<'_> {
        IntegrationRest { client: self }
    }

    pub fn guild_template(&self) -> GuildTemplateRest<'_> {
        GuildTemplateRest { client: self }
    }

    pub fn discovery(&self) -> DiscoveryRest<'_> {
        DiscoveryRest { client: self }
    }

    pub fn application(&self) -> ApplicationRest<'_> {
        ApplicationRest { client: self }
    }

    pub fn billing(&self) -> BillingRest<'_> {
        BillingRest { client: self }
    }

    pub fn entitlement(&self) -> EntitlementRest<'_> {
        EntitlementRest { client: self }
    }

    pub fn store(&self) -> StoreRest<'_> {
        StoreRest { client: self }
    }

    pub fn quests(&self) -> QuestsRest<'_> {
        QuestsRest { client: self }
    }

    pub fn collectibles(&self) -> CollectiblesRest<'_> {
        CollectiblesRest { client: self }
    }

    pub fn promotion(&self) -> PromotionRest<'_> {
        PromotionRest { client: self }
    }

    pub fn notification_center(&self) -> NotificationCenterRest<'_> {
        NotificationCenterRest { client: self }
    }

    pub fn family_center(&self) -> FamilyCenterRest<'_> {
        FamilyCenterRest { client: self }
    }

    pub fn premium_referral(&self) -> PremiumReferralRest<'_> {
        PremiumReferralRest { client: self }
    }

    pub fn safety_hub(&self) -> SafetyHubRest<'_> {
        SafetyHubRest { client: self }
    }

    pub fn presence(&self) -> PresenceRest<'_> {
        PresenceRest { client: self }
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

    pub async fn put<T, B: Clone>(
        &self,
        path: &str,
        body: Option<B>,
        req_properties: Option<RequestProperties>,
    ) -> BoxedResult<T>
    where
        T: DeserializeOwned + Default + Send,
        B: Serialize + Send + Sync,
    {
        self.request(Method::PUT, path, None, body, req_properties)
            .await
    }

    pub async fn patch<T, B: Clone>(
        &self,
        path: &str,
        body: Option<B>,
        req_properties: Option<RequestProperties>,
    ) -> BoxedResult<T>
    where
        T: DeserializeOwned + Default + Send,
        B: Serialize + Send + Sync,
    {
        self.request(Method::PATCH, path, None, body, req_properties)
            .await
    }

    pub async fn delete<T, B: Clone>(
        &self,
        path: &str,
        body: Option<B>,
        req_properties: Option<RequestProperties>,
    ) -> BoxedResult<T>
    where
        T: DeserializeOwned + Default + Send,
        B: Serialize + Send + Sync,
    {
        self.request(Method::DELETE, path, None, body, req_properties)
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
                headers: self.build_headers(req_properties)?,
            })
            .await
    }

    fn build_headers(&self, req_properties: Option<RequestProperties>) -> BoxedResult<HeaderMap> {
        let super_props = build_super_props(&self.profile, &self.client_session, true);
        Ok(RestHeaders {
            authorization: Some(&self.authorization),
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

    pub fn cookie_jar(&self) -> &Arc<Jar> {
        &self.transport.cookie_jar
    }
}

#[derive(Debug, Clone, Builder, Default)]
#[builder(setter(into, strip_option), default)]
pub struct RequestProperties {
    pub context: Option<Context>,
    pub solved_captcha: Option<SolvedCaptcha>,
}

impl RequestProperties {
    pub fn with_context(mut self, context: Context) -> Self {
        self.context = Some(context);
        self
    }

    pub fn with_solved_captcha(mut self, solved_captcha: SolvedCaptcha) -> Self {
        self.solved_captcha = Some(solved_captcha);
        self
    }
}
