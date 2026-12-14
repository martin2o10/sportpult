//! Chat (M6). Alles Regelbasierte funktioniert vollstaendig ohne KI.
//! Optional: Mistral API mit eigenem Key (BYO) aus dem SecretStore, EU/DSGVO.

pub mod mistral;
pub mod rules;
pub mod service;

pub use mistral::{MistralClient, MistralHttpClient};
pub use rules::rule_based_answer;
pub use service::{ChatMsg, ChatService, FALLBACK_HINWEIS};
