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

/// Mistral-Ausfall: Fehlerart ist waehlbar, der Body enthaelt einen
/// Platzhalter-"Token", der nie in der Antwort auftauchen darf.
struct FailingMistral(fn() -> ChatServiceError);
impl MistralClient for FailingMistral {
    fn chat(&self, _messages: &[ChatMsg]) -> Result<String, ChatServiceError> {
        Err((self.0)())
    }
}

fn fallback_pruefen(err: fn() -> ChatServiceError, erwartete_ursache: &str) {
    let conn = setup();
    let svc = ChatService::new(&conn, Some(Box::new(FailingMistral(err))));
    let antwort = svc.ask("gewicht", "telegram").expect("Chat darf bei KI-Ausfall nicht abbrechen");
    assert!(antwort.starts_with(sportpult_chat::FALLBACK_HINWEIS), "gekennzeichnet: {antwort}");
    assert!(antwort.contains(erwartete_ursache), "Ursache genannt: {antwort}");
    let regel = sportpult_chat::rule_based_answer(&conn, "gewicht", Utc::now());
    assert!(antwort.ends_with(&regel), "regelbasierte Antwort angehaengt: {antwort}");
    assert!(!antwort.contains("PLATZHALTER"), "kein Body/keine URL in der Antwort");
    let rows: Vec<(String, String)> = {
        let mut stmt = conn.prepare("SELECT role, content FROM chat_message ORDER BY id").unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(|r| r.unwrap()).collect()
    };
    assert_eq!(rows.len(), 2, "Frage und Ersatzantwort werden gespeichert");
    assert_eq!(rows[1], ("assistant".to_string(), antwort));
}

#[test]
fn mistral_timeout_faellt_auf_regeln_zurueck() {
    fallback_pruefen(
        || ChatServiceError::Transport("https://example.invalid/PLATZHALTER: timed out".into()),
        "Verbindung",
    );
}

#[test]
fn mistral_http_fehler_faellt_auf_regeln_zurueck() {
    fallback_pruefen(
        || ChatServiceError::Http { status: 503, body: "PLATZHALTER-body".into() },
        "HTTP 503",
    );
}

#[test]
fn ohne_key_antwortet_der_chat_regelbasiert_ohne_hinweis() {
    let conn = setup();
    let svc = ChatService::new(&conn, None);
    let antwort = svc.ask("gewicht", "app").unwrap();
    assert!(!antwort.contains(sportpult_chat::FALLBACK_HINWEIS));
    assert_eq!(antwort, sportpult_chat::rule_based_answer(&conn, "gewicht", Utc::now()));
}

#[test]
fn mistral_bekommt_die_frage_genau_einmal() {
    struct Zaehler;
    impl MistralClient for Zaehler {
        fn chat(&self, messages: &[ChatMsg]) -> Result<String, ChatServiceError> {
            Ok(messages.iter().filter(|m| m.role == "user" && m.content == "einmal?").count().to_string())
        }
    }
    let conn = setup();
    let antwort = ChatService::new(&conn, Some(Box::new(Zaehler))).ask("einmal?", "app").unwrap();
    assert_eq!(antwort, "1");
}
