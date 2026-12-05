use super::GatewayClient;
use crate::BoxedResult;
use crate::client_state::ClientState;
use crate::settings::AccountPresence;
use crate::subscriptions::{GuildSelection, SubscriptionEvents, Subscriptions};
use discord_client_structs::structs::client::{ClientProfile, ClientSession};
use discord_client_structs::structs::user::activity::Activity;
use discord_client_structs::structs::user::status::StatusType::{self, Unknown};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

// kept when a new connection has to identify again
#[derive(Clone, Debug)]
pub struct Previous {
    pub(crate) client_state: ClientState,
    pub active: Arc<AtomicBool>,
    pub status: StatusType,
    pub account: AccountPresence,
    pub activities: Vec<Activity>,
    pub idling_millis: u64,
    pub afk: bool,
}

impl Default for Previous {
    fn default() -> Self {
        Self {
            client_state: ClientState::default(),
            active: Arc::new(AtomicBool::new(true)),
            status: Unknown,
            account: AccountPresence::default(),
            activities: Vec::new(),
            idling_millis: 0,
            afk: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct GatewayClientBuilder {
    pub token: String,
    pub automatic_reconnect: bool,
    pub profile: ClientProfile,
    pub capabilities: Option<u32>,
    pub client_build_number: Option<u32>,
    pub native_build_number: Option<u32>,
    pub client_session: Option<ClientSession>,
    pub proxy: Option<String>,
    pub(crate) subscriptions: Subscriptions,
    pub previous: Previous,
}

impl GatewayClientBuilder {
    // use the same session as the REST client
    pub fn client_session(mut self, client_session: ClientSession) -> Self {
        self.client_session = Some(client_session);
        self
    }

    // http, socks5 or socks5h
    pub fn proxy(mut self, proxy: impl Into<String>) -> Self {
        self.proxy = Some(proxy.into());
        self
    }

    pub fn automatic_reconnect(mut self, automatic_reconnect: bool) -> Self {
        self.automatic_reconnect = automatic_reconnect;
        self
    }

    pub fn profile(mut self, profile: ClientProfile) -> Self {
        self.profile = profile;
        self
    }

    pub fn capabilities(mut self, capabilities: u32) -> Self {
        self.capabilities = Some(capabilities);
        self
    }

    pub fn client_build_number(mut self, client_build_number: u32) -> Self {
        self.client_build_number = Some(client_build_number);
        self
    }

    pub fn native_build_number(mut self, native_build_number: u32) -> Self {
        self.native_build_number = Some(native_build_number);
        self
    }

    // after READY
    pub fn subscribe_guilds(mut self, guilds: GuildSelection) -> Self {
        self.subscriptions.guilds = guilds;
        self
    }

    // joined later
    pub fn follow_new_guilds(mut self, follow: bool) -> Self {
        self.subscriptions.follow_new = follow;
        self
    }

    pub fn subscription_events(mut self, events: SubscriptionEvents) -> Self {
        self.subscriptions.events = events;
        self
    }

    pub async fn connect(self) -> BoxedResult<GatewayClient> {
        GatewayClient::connect_with(self).await
    }
}
