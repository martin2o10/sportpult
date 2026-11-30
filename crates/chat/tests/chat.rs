//! Tests fuer regelbasierten Chat und Service-Persistenz (Mock-Mistral).

use chrono::{TimeZone, Utc};
use sportpult_chat::{ChatMsg, ChatService, MistralClient};
use sportpult_chat::service::ChatServiceError;
use sportpult_core::db;

struct MockMistral;
impl MistralClient for MockMistral {
    fn chat(&self, messages: &[ChatMsg]) -> Result<String, ChatServiceError> {
        let last = messages.last().map(|m| m.content.clone()).unwrap_or_default();
        Ok(format!("KI-Antwort auf: {}", last))
    }
}

fn setup() -> sportpult_core::rusqlite::Connection {
    let conn = db::open_in_memory().unwrap();
    // eine Aktivitaet in der aktuellen Woche (heute = Mittwoch 2026-02-25)
    conn.execute(
        "INSERT INTO activity (start_time, duration_s, sport_type, source_master, distance_m)
         VALUES ('2026-02-24T07:00:00Z', 3600, 'running', 'garmin', 12000)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO daily_health (date, source, weight_g, sleep_s, hrv_rmss_ms) VALUES ('2026-02-24', 'garmin', 74200, 28800, 45)",
        [],
    )
    .unwrap();
    conn
}

#[test]
fn regel_km_diese_woche_kommt_aus_der_db() {
    let conn = setup();
    let svc = ChatService::new(&conn, None);
    // now ist echter Zeitpunkt; die Fixture liegt in der Vergangenheit.
    // Deshalb testen wir die Regel direkt mit festem now in dieser Woche.
    let now = Utc.with_ymd_and_hms(2026, 2, 25, 12, 0, 0).unwrap();
    let antwort = sportpult_chat::rule_based_answer(&conn, "Wie viele km bin ich diese Woche gelaufen?", now);
    assert!(antwort.contains("12,0 km"), "Antwort: {}", antwort);
    assert!(antwort.contains("1 Aktivitaeten"), "Antwort: {}", antwort);
    let _ = svc;
}

#[test]
fn regel_gewicht_schlaf_hrv() {
    let conn = setup();
    let now = Utc.with_ymd_and_hms(2026, 2, 25, 12, 0, 0).unwrap();
    assert!(sportpult_chat::rule_based_answer(&conn, "gewicht?", now).contains("74,2 kg"));
    assert!(sportpult_chat::rule_based_answer(&conn, "schlaf letzte woche", now).contains("8,0 h"));
    assert!(sportpult_chat::rule_based_answer(&conn, "hrv", now).contains("45,0 ms"));
}

#[test]
fn service_persistiert_beide_seiten_ohne_ki() {
    let conn = setup();
    let svc = ChatService::new(&conn, None);
    let antwort = svc.ask("hallo", "app").unwrap();
    assert!(!antwort.is_empty());
    let rows: Vec<(String, String, String)> = {
        let mut stmt = conn.prepare("SELECT role, content, channel FROM chat_message ORDER BY id").unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .map(|r| r.unwrap())
            .collect()
    };
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].0, "user");
    assert_eq!(rows[0].2, "app");
    assert_eq!(rows[1].0, "assistant");
    assert_eq!(rows[1].1, antwort);
}

#[test]
fn service_mit_mistral_nimmt_ki_antwort_und_persistiert() {
    let conn = setup();
    let svc = ChatService::new(&conn, Some(Box::new(MockMistral)));
    let antwort = svc.ask("was steht an?", "telegram").unwrap();
    assert_eq!(antwort, "KI-Antwort auf: was steht an?");
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM chat_message", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 2);
    let channel: String = conn
        .query_row("SELECT channel FROM chat_message WHERE role = 'user'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(channel, "telegram");
}

#[test]
fn leere_datenbank_chat_ohne_fehler() {
    let conn = db::open_in_memory().unwrap();
    let svc = ChatService::new(&conn, None);
    let antwort = svc.ask("km diese woche?", "app").unwrap();
    assert!(antwort.contains("0 km"), "leere DB liefert 0 km: {}", antwort);
}
