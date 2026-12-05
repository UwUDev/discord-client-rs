use crate::BoxedResult;
use crate::mfa::MfaType;
use crate::rest::RestClient;
use serde_json::{Value, json};

pub struct AuthRest<'a> {
    pub client: &'a RestClient,
}

impl<'a> AuthRest<'a> {
    pub async fn validate_mfa(
        &self,
        data: String,
        r#type: MfaType,
        ticket: String,
    ) -> BoxedResult<Value> {
        let path = String::from("mfa/finish");

        let payload = json!({
            "data": data,
            "mfa_type": r#type.to_string(),
            "ticket": ticket,
        });

        self.client
            .post::<Value, Value>(&path, Some(payload), None)
            .await
    }
}
