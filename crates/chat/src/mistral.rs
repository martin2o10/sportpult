//! Mistral-Client (M6, optional). BYO-Key aus dem SecretStore, EU/DSGVO
//! (api.mistral.ai). Alles Regelbasierte funktioniert auch ohne diesen Client.

use serde::{Deserialize, Serialize};
use sportpult_core::secrets::Secret;

use crate::service::{ChatMsg, ChatServiceError};

pub const MISTRAL_API: &str = "https://api.mistral.ai/v1/chat/completions";

pub trait MistralClient {
    fn chat(&self, messages: &[ChatMsg]) -> Result<String, ChatServiceError>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MistralMessage {
    pub role: String,
    pub content: String,
}

pub struct MistralHttpClient {
    api_key: Secret,
    model: String,
    agent: ureq::Agent,
}

impl MistralHttpClient {
    /// `api_key` kommt aus dem SecretStore (Key "mistral_api_key"), nie aus dem Code.
    pub fn new(api_key: Secret, model: impl Into<String>) -> Self {
        Self {
            api_key,
            model: model.into(),
            agent: ureq::AgentBuilder::new()
                .timeout(std::time::Duration::from_secs(60))
                .build(),
        }
    }
}

impl MistralClient for MistralHttpClient {
    fn chat(&self, messages: &[ChatMsg]) -> Result<String, ChatServiceError> {
        let msgs: Vec<MistralMessage> = messages
            .iter()
            .map(|m| MistralMessage {
                role: m.role.clone(),
                content: m.content.clone(),
            })
            .collect();
        let body = serde_json::json!({
            "model": self.model,
            "messages": msgs,
        });
        let resp = self
            .agent
            .post(MISTRAL_API)
            .set("Authorization", &format!("Bearer {}", self.api_key.expose()))
            .set("Content-Type", "application/json")
            .send_json(&body);
        match resp {
            Ok(r) => {
                let v: serde_json::Value = r
                    .into_json()
                    .map_err(|e| ChatServiceError::Transport(e.to_string()))?;
                v["choices"][0]["message"]["content"]
                    .as_str()
                    .map(|s| s.to_string())
                    .ok_or_else(|| ChatServiceError::Transport("Antwort ohne content".to_string()))
            }
            Err(ureq::Error::Status(code, r)) => Err(ChatServiceError::Http {
                status: code,
                body: r.into_string().unwrap_or_default(),
            }),
            Err(e) => Err(ChatServiceError::Transport(e.to_string())),
        }
    }
}
