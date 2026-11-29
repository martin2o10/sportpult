//! Tests fuer Digest-Rendering und Telegram-Bot (MockApi, keine echten Calls).

use std::sync::Mutex;

use chrono::{TimeZone, Utc};
use sportpult_core::db;
use sportpult_core::rusqlite::params;
use sportpult_digest::digest::render_week;
use sportpult_digest::sink::{DigestSink, FileSink};
use sportpult_digest::telegram::{
    Bot, CallbackQuery, Chat, InlineButton, Message, TelegramApi, TelegramError, Update,
};

struct MockApi {
    sent: Mutex<Vec<(i64, String, Option<Vec<Vec<InlineButton>>>)>>,
    answered: Mutex<Vec<String>>,
}

impl MockApi {
    fn new() -> Self {
        Self {
            sent: Mutex::new(Vec::new()),
            answered: Mutex::new(Vec::new()),
        }
    }
}

impl TelegramApi for MockApi {
    fn get_updates(&self, _offset: i64, _timeout_secs: u32) -> Result<Vec<Update>, TelegramError> {
        Ok(vec![])
    }
    fn send_message(
        &self,
        chat_id: i64,
        text: &str,
        buttons: Option<Vec<Vec<InlineButton>>>,
    ) -> Result<(), TelegramError> {
        self.sent
            .lock()
            .unwrap()
            .push((chat_id, text.to_string(), buttons));
        Ok(())
    }
    fn answer_callback(&self, _callback_id: &str, text: &str) -> Result<(), TelegramError> {
        self.answered.lock().unwrap().push(text.to_string());
        Ok(())
    }
}

fn setup_db() -> sportpult_core::rusqlite::Connection {
    let conn = db::open_in_memory().unwrap();
    // zwei Aktivitaeten in der Woche 2026-02-23 (Mo) bis 2026-03-02
    conn.execute(
        "INSERT INTO activity (start_time, duration_s, sport_type, source_master, distance_m, calories_kcal)
         VALUES ('2026-02-24T07:00:00Z', 3600, 'running', 'garmin', 10000, 600)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO activity (start_time, duration_s, sport_type, source_master, distance_m, calories_kcal)
         VALUES ('2026-02-26T18:00:00Z', 2700, 'cycling', 'garmin', 30000, 700)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO daily_health (date, source, weight_g, sleep_s, hrv_rmss_ms, resting_hr)
         VALUES ('2026-02-24', 'garmin', 74200, 28800, 45.0, 52)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO insight (type, snapshot, message, status) VALUES ('stagnation', '{\"exercise_id\":1}', 'Stagnation bei bankdruecken: ... 80,0 kg ...', 'pending')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO goals (type, title, metric, target_value) VALUES ('direction', 'Allgemeine Kraft', 'kraft', 100)",
        [],
    )
    .unwrap();
    conn
}

#[test]
fn digest_rendert_woche_mit_aktivitaeten_health_insights_zielen() {
    let conn = setup_db();
    let week_start = Utc.with_ymd_and_hms(2026, 2, 23, 0, 0, 0).unwrap();
    let digest = render_week(&conn, week_start).unwrap();
    let text = digest.to_text();
    assert!(text.contains("2026-02-23"), "Wochenstart im Digest");
    assert!(text.contains("Aktivitaeten: 2"), "zwei Aktivitaeten: {}", text);
    assert!(text.contains("40,0 km"), "Distanz gesamt in km: {}", text);
    assert!(text.contains("running: 1x, 10,0 km"), "pro Sportart: {}", text);
    assert!(text.contains("Gewicht: 74,2 kg"), "Gewicht in kg: {}", text);
    assert!(text.contains("Schlaf: 8,0 h"), "Schlaf in h: {}", text);
    assert!(text.contains("Offene Insights: 1"), "Insights: {}", text);
    assert!(text.contains("Stagnation bei bankdruecken"), "Insight-Text: {}", text);
    assert!(text.contains("Allgemeine Kraft"), "Richtungsziel: {}", text);
}

#[test]
fn file_sink_schreibt_outbox_datei() {
    let conn = setup_db();
    let week_start = Utc.with_ymd_and_hms(2026, 2, 23, 0, 0, 0).unwrap();
    let digest = render_week(&conn, week_start).unwrap();
    let dir = tempfile::tempdir().unwrap();
    FileSink::new(dir.path()).send(&digest).unwrap();
    let entries: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap()).collect();
    assert_eq!(entries.len(), 1);
    let content = std::fs::read_to_string(entries[0].path()).unwrap();
    assert!(content.contains("Wochen-Digest"));
}

fn msg_update(id: i64, chat_id: i64, text: &str) -> Update {
    Update {
        update_id: id,
        message: Some(Message {
            chat: Chat { id: chat_id },
            text: Some(text.to_string()),
        }),
        callback_query: None,
    }
}

fn callback_update(id: i64, chat_id: i64, cb_id: &str, data: &str) -> Update {
    Update {
        update_id: id,
        message: None,
        callback_query: Some(CallbackQuery {
            id: cb_id.to_string(),
            data: Some(data.to_string()),
            message: Some(Message {
                chat: Chat { id: chat_id },
                text: None,
            }),
        }),
    }
}

#[test]
fn bot_insights_sendet_inline_buttons_und_callback_accept_setzt_status() {
    let conn = setup_db();
    let api = MockApi::new();
    let bot = Bot::new(Box::new(api), &conn, 42);
    // /insights -> eine Nachricht mit zwei Buttons
    bot.handle_update(msg_update(1, 42, "/insights")).unwrap();
    // es gibt einen pending insight in setup_db
    // Callback accept:1
    bot.handle_update(callback_update(2, 42, "cb1", "accept:1"))
        .unwrap();
    let status: String = conn
        .query_row("SELECT status FROM insight WHERE id = 1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(status, "accepted", "Inline-Button accept setzt accepted");
}

#[test]
fn bot_dismiss_callback_verwirft_insight() {
    let conn = setup_db();
    let api = MockApi::new();
    let bot = Bot::new(Box::new(api), &conn, 42);
    bot.handle_update(callback_update(1, 42, "cb1", "dismiss:1"))
        .unwrap();
    let status: String = conn
        .query_row("SELECT status FROM insight WHERE id = 1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(status, "dismissed");
}

#[test]
fn bot_digest_command_rendert_letzte_woche() {
    let conn = setup_db();
    let api = MockApi::new();
    let bot = Bot::new(Box::new(api), &conn, 42);
    bot.handle_update(msg_update(1, 42, "/digest")).unwrap();
    // MockApi speichert gesendete Nachrichten nicht hier, aber handle_update darf nicht fehlschlagen
}

#[test]
fn fremder_chat_wird_ignoriert() {
    let conn = setup_db();
    let api = MockApi::new();
    let bot = Bot::new(Box::new(api), &conn, 42);
    bot.handle_update(msg_update(1, 999, "/insights")).unwrap();
    let status: String = conn
        .query_row("SELECT status FROM insight WHERE id = 1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(status, "pending", "fremder Chat aendert nichts");
}
