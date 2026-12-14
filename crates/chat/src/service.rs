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

/// Kennzeichnung einer regelbasierten Ersatzantwort, wenn die KI ausfaellt.
pub const FALLBACK_HINWEIS: &str = "[regelbasiert, KI nicht erreichbar]";

/// Kurze Fehlerursache ohne Antwort-Body oder URL (keine Secrets in Texten).
fn fehler_kurz(e: &ChatServiceError) -> String {
    match e {
        ChatServiceError::Http { status, .. } => format!("HTTP {}", status),
        ChatServiceError::Transport(_) => "Verbindung oder Antwort fehlerhaft".to_string(),
        ChatServiceError::Sqlite(_) => "Datenbankfehler".to_string(),
    }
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
    ///
    /// KI ist nie Pflicht (W12): Ist kein Mistral-Client gesetzt oder schlaegt
    /// der Aufruf fehl (Timeout, HTTP-Fehler, kaputte Antwort), antwortet der
    /// Chat regelbasiert und kennzeichnet das mit [`FALLBACK_HINWEIS`]. Fehler
    /// gibt `ask` nur noch bei Datenbankproblemen zurueck.
    pub fn ask(&self, input: &str, channel: &str) -> Result<String, ChatServiceError> {
        self.persist("user", input, channel, None)?;
        let answer = match &self.mistral {
            Some(client) => {
                // Kontext: System-Prompt + letzte 10 Nachrichten. Die aktuelle
                // Eingabe ist bereits persistiert und damit die letzte davon.
                let mut history = self.recent_history(10)?;
                history.insert(
                    0,
                    ChatMsg {
                        role: "system".to_string(),
                        content: "Du bist der Assistent von Sportpult, einer lokal-first Sport-App. Antworte kurz, ehrlich und auf Deutsch.".to_string(),
                    },
                );
                match client.chat(&history) {
                    Ok(a) => a,
                    Err(e) => format!(
                        "{} ({}) {}",
                        FALLBACK_HINWEIS,
                        fehler_kurz(&e),
                        rule_based_answer(self.conn, input, Utc::now())
                    ),
                }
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
