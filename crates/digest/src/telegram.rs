//! Telegram-Bot (M5): Long-Polling ohne eigenen Server. Inline-Buttons fuer
//! Annehmen/Verwerfen von Insights. Bot-Token kommt aus dem SecretStore.

use chrono::Datelike;
use serde::Deserialize;
use sportpult_core::rusqlite::Connection;
use sportpult_insights::InsightEngine;

use crate::digest::render_week;

#[derive(Debug, thiserror::Error)]
pub enum TelegramError {
    #[error("HTTP {status}: {body}")]
    Status { status: u16, body: String },
    #[error("Transportfehler: {0}")]
    Transport(String),
    #[error("SQLite-Fehler: {0}")]
    Sqlite(#[from] sportpult_core::rusqlite::Error),
}

#[derive(Debug, Clone, Deserialize)]
pub struct Message {
    #[serde(rename = "chat")]
    pub chat: Chat,
    pub text: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Chat {
    pub id: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CallbackQuery {
    pub id: String,
    pub data: Option<String>,
    #[serde(rename = "message")]
    pub message: Option<Message>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Update {
    pub update_id: i64,
    pub message: Option<Message>,
    pub callback_query: Option<CallbackQuery>,
}

/// Inline-Button fuer Annehmen/Verwerfen.
#[derive(Debug, Clone)]
pub struct InlineButton {
    pub text: String,
    pub callback_data: String,
}

pub trait TelegramApi {
    /// Long-Polling: Updates seit `offset`, Timeout in Sekunden.
    fn get_updates(&self, offset: i64, timeout_secs: u32) -> Result<Vec<Update>, TelegramError>;
    fn send_message(
        &self,
        chat_id: i64,
        text: &str,
        buttons: Option<Vec<Vec<InlineButton>>>,
    ) -> Result<(), TelegramError>;
    fn answer_callback(&self, callback_id: &str, text: &str) -> Result<(), TelegramError>;
}

pub struct Bot<'a> {
    api: Box<dyn TelegramApi + 'a>,
    conn: &'a Connection,
    chat_id: i64,
}

impl<'a> Bot<'a> {
    pub fn new(api: Box<dyn TelegramApi + 'a>, conn: &'a Connection, chat_id: i64) -> Self {
        Self { api, conn, chat_id }
    }

    /// Verarbeitet ein einzelnes Update (Long-Polling-Schleife ruft das pro Update).
    pub fn handle_update(&self, update: Update) -> Result<(), TelegramError> {
        if let Some(msg) = update.message {
            if msg.chat.id != self.chat_id {
                return Ok(());
            }
            if let Some(text) = msg.text {
                return self.handle_command(msg.chat.id, &text);
            }
        }
        if let Some(cb) = update.callback_query {
            let chat_id = cb.message.as_ref().map(|m| m.chat.id).unwrap_or(self.chat_id);
            if let Some(data) = cb.data {
                return self.handle_callback(&cb.id, chat_id, &data);
            }
        }
        Ok(())
    }

    fn handle_command(&self, chat_id: i64, text: &str) -> Result<(), TelegramError> {
        let engine = InsightEngine::new(self.conn);
        match text.trim() {
            "/digest" => {
                let now = chrono::Utc::now();
                let monday = now.date_naive() - chrono::Duration::days(now.weekday().num_days_from_monday() as i64 + 7);
                let week_start = monday.and_hms_opt(0, 0, 0).unwrap().and_utc();
                let digest = render_week(self.conn, week_start)?;
                self.api.send_message(chat_id, &digest.to_text(), None)?;
            }
            "/insights" => {
                let pending = engine.pending()?;
                if pending.is_empty() {
                    self.api.send_message(chat_id, "Keine offenen Insights.", None)?;
                } else {
                    for (id, msg, _snap) in &pending {
                        self.api.send_message(
                            chat_id,
                            &format!("#{}: {}", id, msg),
                            Some(vec![vec![
                                InlineButton {
                                    text: "Annehmen".to_string(),
                                    callback_data: format!("accept:{}", id),
                                },
                                InlineButton {
                                    text: "Verwerfen".to_string(),
                                    callback_data: format!("dismiss:{}", id),
                                },
                            ]]),
                        )?;
                    }
                }
            }
            other => {
                self.api.send_message(
                    chat_id,
                    &format!("Unbekannter Befehl: {}. Befehle: /digest, /insights", other),
                    None,
                )?;
            }
        }
        Ok(())
    }

    fn handle_callback(&self, callback_id: &str, chat_id: i64, data: &str) -> Result<(), TelegramError> {
        // Nur der eigene Chat darf Callbacks ausloesen (Review P11d)
        if chat_id != self.chat_id {
            return Ok(());
        }
        let engine = InsightEngine::new(self.conn);
        let (action, id_str) = data.split_once(':').unwrap_or(("", ""));
        let Ok(id) = id_str.parse::<i64>() else {
            self.api.answer_callback(callback_id, "Ungueltige Insight-ID")?;
            return Ok(());
        };
        let ok = match action {
            "accept" => engine.accept(id)?,
            "dismiss" => engine.dismiss(id)?,
            _ => false,
        };
        let text = if ok {
            match action {
                "accept" => format!("Insight #{} angenommen.", id),
                "dismiss" => format!("Insight #{} verworfen.", id),
                _ => "Unbekannte Aktion.".to_string(),
            }
        } else {
            format!("Insight #{} war nicht mehr offen.", id)
        };
        self.api.answer_callback(callback_id, &text)?;
        self.api.send_message(chat_id, &text, None)?;
        Ok(())
    }
}

/// Sichere Fehlermeldung ohne URL und ohne Token (Review P7b).
pub fn telegram_fehler_sicher(method: &str, status: u16) -> TelegramError {
    if status == 0 {
        TelegramError::Transport(format!(
            "telegram {} -> Transportfehler (URL mit Token wird nicht geloggt)",
            method
        ))
    } else {
        TelegramError::Transport(format!("telegram {} -> HTTP {}", method, status))
    }
}

/// Referenz-Wrapper, damit der Bot dieselbe API wie die Schleife nutzt.
struct ApiRef<'a>(&'a dyn TelegramApi);
impl TelegramApi for ApiRef<'_> {
    fn get_updates(&self, o: i64, t: u32) -> Result<Vec<Update>, TelegramError> {
        self.0.get_updates(o, t)
    }
    fn send_message(&self, c: i64, t: &str, b: Option<Vec<Vec<InlineButton>>>) -> Result<(), TelegramError> {
        self.0.send_message(c, t, b)
    }
    fn answer_callback(&self, id: &str, t: &str) -> Result<(), TelegramError> {
        self.0.answer_callback(id, t)
    }
}

/// Long-Polling-Schleife ohne eigenen Server: holt Updates seit `offset`,
/// verarbeitet sie ueber den Bot, bis `stop` gesetzt wird.
pub fn poll_loop(
    api: &dyn TelegramApi,
    conn: &Connection,
    chat_id: i64,
    stop: &std::sync::Arc<std::sync::atomic::AtomicBool>,
    mut offset: i64,
) {
    let bot = Bot::new(Box::new(ApiRef(api)), conn, chat_id);
    while !stop.load(std::sync::atomic::Ordering::Relaxed) {
        match api.get_updates(offset, 25) {
            Ok(updates) => {
                for u in updates {
                    offset = u.update_id + 1;
                    let _ = bot.handle_update(u);
                }
            }
            Err(_) => std::thread::sleep(std::time::Duration::from_secs(2)),
        }
    }
}

/// Produktions-Client: Telegram Bot API per HTTPS (ureq), Long-Polling.
pub struct TelegramHttpClient {
    token: String,
    agent: ureq::Agent,
}

impl TelegramHttpClient {
    /// Token kommt aus dem SecretStore (Key "telegram_bot_token"), nie aus dem Code.
    pub fn new(token: String) -> Self {
        Self {
            token,
            agent: ureq::AgentBuilder::new()
                .timeout(std::time::Duration::from_secs(60))
                .build(),
        }
    }

    fn api_url(&self, method: &str) -> String {
        format!("https://api.telegram.org/bot{}/{}", self.token, method)
    }

    fn call(&self, method: &str, body: serde_json::Value) -> Result<serde_json::Value, TelegramError> {
        let resp = self
            .agent
            .post(&self.api_url(method))
            .send_json(&body);
        match resp {
            Ok(r) => {
                let v: serde_json::Value = r
                    .into_json()
                    .map_err(|_e| telegram_fehler_sicher(method, 0))?;
                if v["ok"].as_bool().unwrap_or(false) {
                    Ok(v["result"].clone())
                } else {
                    // nur Telegrams eigene Fehlerbeschreibung, gekuerzt
                    let desc = v["description"].as_str().unwrap_or("unbekannt");
                    let kurz: String = desc.chars().take(200).collect();
                    Err(TelegramError::Status {
                        status: 0,
                        body: kurz,
                    })
                }
            }
            // WICHTIG: ureq-Fehler enthalten die URL mitsamt Bot-Token. Nie weiterreichen.
            Err(ureq::Error::Status(code, _r)) => Err(telegram_fehler_sicher(method, code)),
            Err(_e) => Err(telegram_fehler_sicher(method, 0)),
        }
    }
}

impl TelegramApi for TelegramHttpClient {
    fn get_updates(&self, offset: i64, timeout_secs: u32) -> Result<Vec<Update>, TelegramError> {
        let v = self.call(
            "getUpdates",
            serde_json::json!({"offset": offset, "timeout": timeout_secs}),
        )?;
        serde_json::from_value(v).map_err(|e| TelegramError::Transport(e.to_string()))
    }

    fn send_message(
        &self,
        chat_id: i64,
        text: &str,
        buttons: Option<Vec<Vec<InlineButton>>>,
    ) -> Result<(), TelegramError> {
        let mut body = serde_json::json!({"chat_id": chat_id, "text": text});
        if let Some(rows) = buttons {
            let keyboard: Vec<Vec<serde_json::Value>> = rows
                .into_iter()
                .map(|row| {
                    row.into_iter()
                        .map(|b| serde_json::json!({"text": b.text, "callback_data": b.callback_data}))
                        .collect()
                })
                .collect();
            body["reply_markup"] = serde_json::json!({"inline_keyboard": keyboard});
        }
        self.call("sendMessage", body)?;
        Ok(())
    }

    fn answer_callback(&self, callback_id: &str, text: &str) -> Result<(), TelegramError> {
        self.call(
            "answerCallbackQuery",
            serde_json::json!({"callback_query_id": callback_id, "text": text}),
        )?;
        Ok(())
    }
}
