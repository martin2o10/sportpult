//! P7b: Telegram-Fehler enthalten weder URL noch Bot-Token.

use sportpult_digest::telegram::telegram_fehler_sicher;

#[test]
fn telegram_fehler_enthaelt_keine_url_mit_token() {
    let err = telegram_fehler_sicher("getUpdates", 401);
    let s = err.to_string();
    assert!(!s.contains("api.telegram.org"), "keine URL im Fehler: {}", s);
    assert!(!s.contains("bot123456:ABC"), "kein Token: {}", s);
    assert!(s.contains("HTTP 401"), "Status bleibt erhalten: {}", s);
    let err2 = telegram_fehler_sicher("sendMessage", 0);
    assert!(!err2.to_string().contains("api.telegram.org"));
}

#[test]
fn bot_callback_nur_aus_eigenem_chat() {
    use sportpult_core::db;
    use sportpult_digest::telegram::{Bot, CallbackQuery, Chat, InlineButton, Message, TelegramApi, TelegramError, Update};
    use std::sync::Mutex;
    struct MockApi {
        sent: Mutex<Vec<String>>,
    }
    impl TelegramApi for MockApi {
        fn get_updates(&self, _o: i64, _t: u32) -> Result<Vec<Update>, TelegramError> {
            Ok(vec![])
        }
        fn send_message(&self, _c: i64, text: &str, _b: Option<Vec<Vec<InlineButton>>>) -> Result<(), TelegramError> {
            self.sent.lock().unwrap().push(text.to_string());
            Ok(())
        }
        fn answer_callback(&self, _id: &str, _t: &str) -> Result<(), TelegramError> {
            Ok(())
        }
    }
    let conn = db::open_in_memory().unwrap();
    conn.execute(
        "INSERT INTO insight (type, snapshot, message, status) VALUES ('stagnation', '{}', 'Test', 'pending')",
        [],
    )
    .unwrap();
    let bot = Bot::new(Box::new(MockApi { sent: Mutex::new(Vec::new()) }), &conn, 42);
    let upd = Update {
        update_id: 1,
        message: None,
        callback_query: Some(CallbackQuery {
            id: "cb".to_string(),
            data: Some("accept:1".to_string()),
            message: Some(Message {
                chat: Chat { id: 999 },
                text: None,
            }),
        }),
    };
    bot.handle_update(upd).unwrap();
    let status: String = conn
        .query_row("SELECT status FROM insight WHERE id = 1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(status, "pending", "fremder Chat darf Callback nicht ausfuehren");
}

#[test]
fn digest_leere_woche_ohne_fehler() {
    use chrono::{TimeZone, Utc};
    use sportpult_core::db;
    use sportpult_digest::digest::render_week;
    let conn = db::open_in_memory().unwrap();
    let week_start = Utc.with_ymd_and_hms(2026, 2, 23, 0, 0, 0).unwrap();
    let digest = render_week(&conn, week_start).unwrap();
    assert!(digest.to_text().contains("Aktivitaeten: 0"));
}

#[test]
fn poll_loop_verarbeitet_updates_bis_stop() {
    use sportpult_core::db;
    use sportpult_digest::telegram::{
        poll_loop, Bot, CallbackQuery, Chat, InlineButton, Message, TelegramApi, TelegramError,
        Update,
    };
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    struct MockApi {
        updates: Mutex<Vec<Update>>,
    }
    impl TelegramApi for MockApi {
        fn get_updates(&self, _o: i64, _t: u32) -> Result<Vec<Update>, TelegramError> {
            Ok(std::mem::take(&mut *self.updates.lock().unwrap()))
        }
        fn send_message(&self, _c: i64, _t: &str, _b: Option<Vec<Vec<InlineButton>>>) -> Result<(), TelegramError> {
            Ok(())
        }
        fn answer_callback(&self, _id: &str, _t: &str) -> Result<(), TelegramError> {
            Ok(())
        }
    }

    let conn = db::open_in_memory().unwrap();
    conn.execute(
        "INSERT INTO insight (type, snapshot, message, status) VALUES ('stagnation', '{}', 'Test', 'pending')",
        [],
    )
    .unwrap();
    let api = MockApi {
        updates: Mutex::new(vec![Update {
            update_id: 10,
            message: None,
            callback_query: Some(CallbackQuery {
                id: "cb".to_string(),
                data: Some("accept:1".to_string()),
                message: Some(Message {
                    chat: Chat { id: 42 },
                    text: None,
                }),
            }),
        }]),
    };
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    // Stop nach kurzer Zeit von aussen setzen
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        stop2.store(true, Ordering::Relaxed);
    });
    poll_loop(&api, &conn, 42, &stop, 0);
    let status: String = conn
        .query_row("SELECT status FROM insight WHERE id = 1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(status, "accepted", "Long-Polling hat das Update verarbeitet");
    let _ = Bot::new; // Bot-Typ bleibt oeffentlich nutzbar
}
