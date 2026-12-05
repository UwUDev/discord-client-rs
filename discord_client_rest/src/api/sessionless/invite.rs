use crate::BoxedResult;
use crate::sessionless::SessionlessClient;
use discord_client_structs::structs::channel::invite::Invite;
use std::collections::HashMap;

pub struct SessionlessInviteRest<'a> {
    pub client: &'a SessionlessClient,
}

impl<'a> SessionlessInviteRest<'a> {
    pub async fn get_invite(&self, code: String) -> BoxedResult<Invite> {
        let path = format!("invites/{}", code);

        let mut params = HashMap::new();
        params.insert("with_counts".to_string(), "true".to_string());
        params.insert("with_expiration".to_string(), "true".to_string());
        params.insert("with_permissions".to_string(), "true".to_string());
        params.insert("with_games".to_string(), "true".to_string());

        self.client.get::<Invite>(&path, Some(params), None).await
    }
}
