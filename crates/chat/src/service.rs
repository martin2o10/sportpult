//! Chat-Service: persistiert Dialog in chat_message, beantwortet regelbasiert
//! oder optional ueber Mistral (BYO). Kanal: app, telegram, email.

use chrono::Utc;
use sportpult_core::rusqlite::{Connection, params};

use crate::mistral::MistralClient;
use crate::rules::rule_based_answer;

#[derive(Debug, thiserror::Error)]
pub enum ChatServiceError {
    #[error("SQLite-Fehler: {0}")]
    Sqlite(#[from] sportpult_core::rusqlite::Error),
    #[error("HTTP {status}: {body}")]
    Http { status: u16, body: String },
    #[error("Transportfehler: {0}")]
    Transport(String),
}

#[derive(Debug, Clone)]
pub struct ChatMsg {
    pub role: String,
    pub content: String,
}

pub struct ChatService<'a> {
    conn: &'a Connection,
    mistral: Option<Box<dyn MistralClient>>,
}

impl<'a> ChatService<'a> {
    pub fn new(conn: &'a Connection, mistral: Option<Box<dyn MistralClient>>) -> Self {
        Self { conn, mistral }
    }

    /// Fragt den Chat und persistiert beide Seiten in chat_message.
    pub fn ask(&self, input: &str, channel: &str) -> Result<String, ChatServiceError> {
        self.persist("user", input, channel, None)?;
        let answer = match &self.mistral {
            Some(client) => {
                // Kontext: letzte 10 Nachrichten + System-Prompt
                let mut history = self.recent_history(10)?;
                history.insert(
                    0,
                    ChatMsg {
                        role: "system".to_string(),
                        content: "Du bist der Assistent von Sportpult, einer lokal-first Sport-App. Antworte kurz, ehrlich und auf Deutsch.".to_string(),
                    },
                );
                history.push(ChatMsg {
                    role: "user".to_string(),
                    content: input.to_string(),
                });
                client.chat(&history)?
            }
            None => rule_based_answer(self.conn, input, Utc::now()),
        };
        self.persist("assistant", &answer, channel, None)?;
        Ok(answer)
    }

    fn persist(
        &self,
        role: &str,
        content: &str,
        channel: &str,
        insight_id: Option<i64>,
    ) -> Result<(), ChatServiceError> {
        self.conn.execute(
            "INSERT INTO chat_message (role, content, channel, insight_id) VALUES (?1, ?2, ?3, ?4)",
            params![role, content, channel, insight_id],
        )?;
        Ok(())
    }

    fn recent_history(&self, limit: i64) -> Result<Vec<ChatMsg>, ChatServiceError> {
        let mut stmt = self.conn.prepare(
            "SELECT role, content FROM chat_message ORDER BY id DESC LIMIT ?1",
        )?;
        let mut rows: Vec<ChatMsg> = stmt
            .query_map(params![limit], |r| {
                Ok(ChatMsg {
                    role: r.get(0)?,
                    content: r.get(1)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        rows.reverse();
        Ok(rows)
    }
}
