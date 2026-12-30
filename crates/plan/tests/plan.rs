//! Trainingsplan als Text. Alle Werte sind erfunden.

use anthropic::transport::mock::{InstantSleep, MockHttpClient};
use anthropic::Client;
use chrono::NaiveDate;
use serde_json::json;
use sportpult_core::{db, rusqlite::Connection};
use sportpult_plan::{auftrag, claude, fassungen, profil, wochen, Trainingsprofil};

fn heute() -> NaiveDate {
    "2026-06-10".parse().unwrap() // Mittwoch, Montag ist der 8.6.
}

fn ziel(conn: &Connection) {
    conn.execute_batch(
        "INSERT INTO goals (type, title, sport_type, target_date) VALUES ('event', 'Testlauf', 'running', '2026-10-04');",
    )
    .unwrap();
}

fn einheit(conn: &Connection, start: &str, sport: &str, genau: Option<&str>, quelle: &str, km: f64) {
    conn.execute(
        "INSERT INTO activity (start_time, duration_s, sport_type, source_sport, source_master, distance_m)
         VALUES (?1, 3600, ?2, ?3, ?4, ?5)",
        (start, sport, genau, quelle, km * 1000.0),
    )
    .unwrap();
}

#[test]
fn profil_wird_geprueft_und_gespeichert() {
    let conn = db::open_in_memory().unwrap();
    assert!(profil::laden(&conn).unwrap() == Trainingsprofil::default());
    let p = Trainingsprofil {
        stunden_von: Some(3.0),
        stunden_bis: Some(5.0),
        einheiten: Some(3),
        ausruestung: "Testhantel".into(),
        ..Default::default()
    };
    profil::speichern(&conn, &p).unwrap();
    assert!(profil::laden(&conn).unwrap() == p);
    assert!(profil::speichern(&conn, &Trainingsprofil { stunden_von: Some(99.0), ..p.clone() }).is_err());
    assert!(profil::speichern(&conn, &Trainingsprofil { stunden_bis: Some(1.0), ..p }).is_err());
}

#[test]
fn wochen_trennen_radtypen_und_behalten_unbekannte_sportarten() {
    let conn = db::open_in_memory().unwrap();
    einheit(&conn, "2026-06-09T10:00:00Z", "cycling", Some("gravel_cycling"), "garmin", 40.0);
    einheit(&conn, "2026-06-10T10:00:00Z", "cycling", Some("road_biking"), "garmin", 60.0);
    einheit(&conn, "2026-06-10T12:00:00Z", "other", Some("rock_climbing"), "garmin", 0.0);
    einheit(&conn, "2026-06-03T10:00:00Z", "yoga", Some("yoga"), "garmin", 0.0);
    let w = wochen::uebersicht(&conn, heute(), 2, false).unwrap();
    assert_eq!(w[0].montag.to_string(), "2026-06-01");
    assert_eq!(w[0].je_sportart["Yoga"].anzahl, 1);
    assert_eq!(w[1].je_sportart.keys().collect::<Vec<_>>(), ["Gravel", "Rennrad", "Rock Climbing"]);
    assert_eq!(w[1].je_sportart["Gravel"].distanz_m, 40_000.0);
    assert_eq!(w[1].dauer_s, 3.0 * 3600.0);
}

#[test]
fn auftrag_enthaelt_rahmen_aber_keine_strava_daten() {
    let conn = db::open_in_memory().unwrap();
    assert!(auftrag::bauen(&conn, heute(), None).is_err(), "ohne Ziel kein Plan");
    ziel(&conn);
    profil::speichern(
        &conn,
        &Trainingsprofil {
            stunden_von: Some(3.0),
            einheiten: Some(4),
            einschraenkungen: "Testeinschränkung".into(),
            ausruestung: "Testhantel".into(),
            ..Default::default()
        },
    )
    .unwrap();
    einheit(&conn, "2026-06-09T10:00:00Z", "running", None, "garmin", 11.0);
    einheit(&conn, "2026-06-09T15:00:00Z", "swimming", None, "strava", 77.0);
    let t = auftrag::bauen(&conn, heute(), None).unwrap();
    for teil in ["2026-06-15", "Testlauf", "Einheiten pro Woche: 4", "Testeinschränkung", "Testhantel", "11.0 km"] {
        assert!(t.contains(teil), "fehlt: {teil}\n{t}");
    }
    assert!(!t.contains("Schwimmen") && !t.contains("77.0"));
}

#[test]
fn rueckmeldung_passt_plan_an_und_bleibt_erhalten() {
    let conn = db::open_in_memory().unwrap();
    ziel(&conn);
    assert!(auftrag::bauen(&conn, heute(), Some("zu viel")).is_err(), "ohne Plan nichts anzupassen");
    fassungen::speichern(&conn, "PLAN EINS", "claude", None).unwrap();
    let t = auftrag::bauen(&conn, heute(), Some("Dienstag geht nie")).unwrap();
    assert!(t.contains("PLAN EINS") && t.contains("Dienstag geht nie"));
    fassungen::speichern(&conn, "PLAN ZWEI", "claude", Some("Dienstag geht nie")).unwrap();
    assert_eq!(fassungen::aktuelle(&conn).unwrap().unwrap().content, "PLAN ZWEI");
    assert_eq!(fassungen::alle(&conn).unwrap().len(), 2);
    assert!(auftrag::bauen(&conn, heute(), None).unwrap().contains("Dienstag geht nie"));
}

#[test]
fn wochen_ausnahme_gilt_nur_fuer_ihre_woche() {
    let conn = db::open_in_memory().unwrap();
    ziel(&conn);
    let ausnahme = auftrag::nur_woche("2026-06-08".parse().unwrap(), "nur zwei Tage Zeit");
    fassungen::speichern(&conn, "PLAN", "claude", Some(&ausnahme)).unwrap();
    let jetzt = auftrag::bauen(&conn, heute(), Some(&ausnahme)).unwrap();
    assert!(jetzt.contains("Ändere nur die Woche ab 2026-06-08"));
    let spaeter = auftrag::bauen(&conn, "2026-06-16".parse().unwrap(), None).unwrap();
    assert!(!spaeter.contains("nur zwei Tage Zeit"));
}

fn client(mock: &MockHttpClient) -> Client {
    Client::builder()
        .api_key("test-key")
        .max_retries(0)
        .http_client(mock.clone())
        .async_sleep(InstantSleep::new())
        .build()
        .unwrap()
}

fn antwort(mock: &MockHttpClient, text: &str, stop: &str) {
    mock.push_events([
        ("message_start", json!({"type": "message_start", "message": {"id": "msg_1", "type": "message", "role": "assistant",
            "model": claude::MODELL, "content": [], "stop_reason": null, "stop_sequence": null,
            "usage": {"input_tokens": 1, "output_tokens": 1}}})),
        ("content_block_start", json!({"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}})),
        ("content_block_delta", json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": text}})),
        ("content_block_stop", json!({"type": "content_block_stop", "index": 0})),
        ("message_delta", json!({"type": "message_delta", "delta": {"stop_reason": stop, "stop_sequence": null}, "usage": {"output_tokens": 5}})),
        ("message_stop", json!({"type": "message_stop"})),
    ]);
}

#[tokio::test]
async fn claude_antwort_wird_uebernommen_abbruch_nicht() {
    let mock = MockHttpClient::new();
    antwort(&mock, "  Mein Plan  ", "end_turn");
    antwort(&mock, "halber Plan", "max_tokens");
    antwort(&mock, "", "refusal");
    mock.push_json(401, json!({"type": "error", "error": {"type": "authentication_error", "message": "x"}}));
    let c = client(&mock);
    assert_eq!(claude::plan_erstellen(&c, "Auftrag").await.unwrap(), "Mein Plan");
    assert!(claude::plan_erstellen(&c, "Auftrag").await.is_err());
    assert!(claude::plan_erstellen(&c, "Auftrag").await.is_err());
    let e = claude::plan_erstellen(&c, "Auftrag").await.unwrap_err().to_string();
    assert!(e.contains("API-Key"), "{e}");
}
