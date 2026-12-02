use crate::BoxedResult;
use crate::rest::{RequestProperties, RestClient};
use crate::structs::context::Context;
use discord_client_structs::structs::message::Message;
use discord_client_structs::structs::message::query::{
    MessageQuery, MessageSearchQuery, MessageSearchResult,
};
use serde_json::{Value, json};
use std::collections::HashMap;

fn nonce() -> String {
    let ms = chrono::Utc::now().timestamp_millis() - 1_420_070_400_000;
    (ms << 22).to_string()
}

// Phoenix order, then what the message adds
fn send_body(message: &Message) -> BoxedResult<Value> {
    let mut body = json!({
        "mobile_network_type": "unknown",
        "content": message.content.as_deref().unwrap_or(""),
        "nonce": message.nonce.clone().unwrap_or_else(nonce),
        "enforce_nonce": true,
        "tts": message.tts,
        "flags": message.flags,
    });
    if let (Value::Object(body), Value::Object(extra)) = (&mut body, serde_json::to_value(message)?)
    {
        for (key, value) in extra {
            let empty = value.is_null() || value.as_array().is_some_and(|v| v.is_empty());
            if !empty && key != "type" && !body.contains_key(&key) {
                body.insert(key, value);
            }
        }
    }
    Ok(body)
}

pub struct MessageRest<'a> {
    pub channel_id: u64,
    pub client: &'a RestClient,
}

impl<'a> MessageRest<'a> {
    pub async fn send(&self, message: Message) -> BoxedResult<Message> {
        let path = format!("channels/{}/messages", self.channel_id);

        let props = RequestProperties::default().with_context(Context::ChatInputContext);

        self.client
            .post::<Message, Value>(&path, Some(send_body(&message)?), Some(props))
            .await
    }

    pub async fn edit(&self, message_id: u64, message: Message) -> BoxedResult<Message> {
        let path = format!("channels/{}/messages/{}", self.channel_id, message_id);

        self.client
            .patch::<Message, Message>(&path, Some(message), None)
            .await
    }

    pub async fn delete(&self, channel_id: u64) -> BoxedResult<()> {
        let path = format!("channels/{}/messages/{}", self.channel_id, channel_id);

        self.client.delete::<_, ()>(&path, None::<()>, None).await
    }

    pub async fn get_channel_messages(&self, query: MessageQuery) -> BoxedResult<Vec<Message>> {
        let path = format!("channels/{}/messages", self.channel_id);

        let value: Value = self.client.get(&path, Some(query.to_map()), None).await?;

        Ok(crate::lenient::parse_lenient_vec(value))
    }

    pub async fn search_dm_messages(
        &self,
        query: MessageSearchQuery,
    ) -> BoxedResult<MessageSearchResult> {
        let path = format!("channels/{}/messages/search", self.channel_id);

        self.client
            .get::<MessageSearchResult>(&path, Some(query.to_map()), None)
            .await
    }

    pub async fn pin(&self, message_id: u64) -> BoxedResult<()> {
        let path = format!("channels/{}/pins/{}", self.channel_id, message_id);

        self.client.put::<_, ()>(&path, None::<()>, None).await
    }

    pub async fn unpin(&self, message_id: u64) -> BoxedResult<()> {
        let path = format!("channels/{}/pins/{}", self.channel_id, message_id);

        self.client.delete::<_, ()>(&path, None::<()>, None).await
    }

    pub async fn get_pinned_messages(&self) -> BoxedResult<Vec<Message>> {
        let path = format!("channels/{}/pins", self.channel_id);

        self.client.get::<Vec<Message>>(&path, None, None).await
    }

    pub async fn add_reaction(
        &self,
        message_id: u64,
        emoji: String,
        burst: bool,
    ) -> BoxedResult<()> {
        let path = format!(
            "channels/{}/messages/{}/reactions/{}/@me?location=Message+Hover+Bar&type={}",
            self.channel_id, message_id, emoji, burst as u8
        );
        self.client.put::<_, ()>(&path, None::<()>, None).await
    }

    pub async fn get_reactions(
        &self,
        message_id: u64,
        emoji: String,
        burst: bool,
        limit: u16,
        after: Option<u64>,
    ) -> BoxedResult<Vec<discord_client_structs::structs::user::User>> {
        let path = format!(
            "channels/{}/messages/{}/reactions/{}",
            self.channel_id, message_id, emoji
        );

        let mut query = HashMap::new();
        query.insert(
            "type".to_string(),
            if burst { "1" } else { "0" }.to_string(),
        );
        query.insert("limit".to_string(), limit.to_string());
        if let Some(after) = after {
            query.insert("after".to_string(), after.to_string());
        }

        self.client.get(&path, Some(query), None).await
    }

    pub async fn delete_all_reactions(&self, message_id: u64) -> BoxedResult<()> {
        let path = format!(
            "channels/{}/messages/{}/reactions",
            self.channel_id, message_id
        );

        self.client.delete::<(), ()>(&path, None::<()>, None).await
    }

    pub async fn delete_all_reactions_for_emoji(
        &self,
        message_id: u64,
        emoji: String,
    ) -> BoxedResult<()> {
        let path = format!(
            "channels/{}/messages/{}/reactions/{}",
            self.channel_id, message_id, emoji
        );

        self.client.delete::<(), ()>(&path, None::<()>, None).await
    }

    pub async fn crosspost(&self, message_id: u64) -> BoxedResult<Message> {
        let path = format!(
            "channels/{}/messages/{}/crosspost",
            self.channel_id, message_id
        );

        self.client
            .post::<Message, ()>(&path, None::<()>, None)
            .await
    }

    pub async fn bulk_delete(&self, message_ids: Vec<u64>) -> BoxedResult<()> {
        let path = format!("channels/{}/messages/bulk-delete", self.channel_id);

        let body = json!({
            "messages": message_ids.iter().map(|id| id.to_string()).collect::<Vec<_>>(),
        });

        self.client.post::<(), Value>(&path, Some(body), None).await
    }

    pub async fn acknowledge(&self, message_id: u64) -> BoxedResult<Value> {
        let path = format!("channels/{}/messages/{}/ack", self.channel_id, message_id);

        let body = json!({ "token": Value::Null });

        self.client
            .post::<Value, Value>(&path, Some(body), None)
            .await
    }

    pub async fn remove_reaction(
        &self,
        message_id: u64,
        emoji: String,
        user_id: Option<u64>,
        burst: bool,
    ) -> BoxedResult<()> {
        let reaction_type = if burst { 1 } else { 0 };
        let reaction_user = match user_id {
            Some(user_id) => user_id.to_string(),
            None => String::from("@me"),
        };

        let path = format!(
            "channels/{}/messages/{}/reactions/{}/{}/{}",
            self.channel_id, message_id, emoji, reaction_type, reaction_user
        );

        self.client.delete::<_, ()>(&path, None::<()>, None).await
    }

    pub async fn end_poll(&self, message_id: u64) -> BoxedResult<Message> {
        let path = format!("channels/{}/polls/{}/expire", self.channel_id, message_id);

        self.client
            .post::<Message, ()>(&path, None::<()>, None)
            .await
    }

    pub async fn get_answer_voters(
        &self,
        message_id: u64,
        answer_id: u64,
        limit: u16,
        after: Option<u64>,
    ) -> BoxedResult<Value> {
        let path = format!(
            "channels/{}/polls/{}/answers/{}",
            self.channel_id, message_id, answer_id
        );

        let mut query = HashMap::new();
        query.insert("limit".to_string(), limit.to_string());
        if let Some(after) = after {
            query.insert("after".to_string(), after.to_string());
        }

        self.client.get(&path, Some(query), None).await
    }

    pub async fn add_poll_vote(&self, message_id: u64, answer_ids: Vec<u64>) -> BoxedResult<()> {
        let path = format!(
            "channels/{}/polls/{}/answers/@me",
            self.channel_id, message_id
        );

        let body = json!({ "answer_ids": answer_ids });

        self.client.put::<(), Value>(&path, Some(body), None).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn send_body_matches_phoenix() {
        let message = Message {
            content: Some("test".to_string()),
            nonce: Some("1".to_string()),
            ..Default::default()
        };
        assert_eq!(
            send_body(&message).unwrap().to_string(),
            r#"{"mobile_network_type":"unknown","content":"test","nonce":"1","enforce_nonce":true,"tts":false,"flags":0}"#
        );
    }
}
