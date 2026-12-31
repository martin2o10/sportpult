//! Schluesselbund von Windows, gleichzeitig aus mehreren Threads genutzt: so
//! greifen Abgleich und Oberflaeche zu. Laeuft in der CI auf Windows.
#![cfg(windows)]

use sportpult_core::secrets::{default_store, Secret};

/// Die Tests nacheinander: Jeder Prozess prueft den Schluesselbund mit demselben
/// Probe-Eintrag, gleichzeitig kaemen sie sich in die Quere.
static NACHEINANDER: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn verbindung() -> rusqlite::Connection {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE secret_store (key TEXT PRIMARY KEY, value TEXT NOT NULL, backend TEXT NOT NULL, updated_at TEXT)",
    )
    .unwrap();
    conn
}

#[test]
fn gespeicherter_zugang_wird_auch_bei_gleichzeitigem_lesen_gefunden() {
    let _allein = NACHEINANDER.lock().unwrap_or_else(|e| e.into_inner());
    let key = "test_gleichzeitig";
    let lang = "x".repeat(2500);
    let conn = verbindung();
    default_store(&conn).set(key, &Secret::new(lang.clone())).unwrap();
    let fehlend: usize = std::thread::scope(|s| {
        let laeufe: Vec<_> = (0..4)
            .map(|_| {
                s.spawn(|| {
                    let conn = verbindung();
                    (0..50)
                        .filter(|_| {
                            let wert = default_store(&conn).get(key).unwrap();
                            wert.map(|w| w.expose() != lang).unwrap_or(true)
                        })
                        .count()
                })
            })
            .collect();
        laeufe.into_iter().map(|l| l.join().unwrap()).sum()
    });
    default_store(&conn).delete(key).unwrap();
    assert_eq!(fehlend, 0, "von 200 Lesevorgaengen fanden so viele den Zugang nicht");
}

/// Zwei Benutzer: gleicher Schluessel, getrennte Zugaenge. Eigener Prozess je
/// Benutzer, so wie in der App.
#[test]
fn zugaenge_der_benutzer_sind_getrennt() {
    use sportpult_core::secrets::{benutzer_festlegen, zugaenge_loeschen};
    const KEY: &str = "test_benutzer";
    if let Ok(wer) = std::env::var("SPORTPULT_TEST_BENUTZER") {
        benutzer_festlegen((wer != "1").then_some(wer.as_str()));
        let conn = verbindung();
        let store = default_store(&conn);
        match std::env::var("SPORTPULT_TEST_WERT").unwrap().as_str() {
            "" => assert!(store.get(KEY).unwrap().is_none()),
            w if w.starts_with('=') => assert_eq!(store.get(KEY).unwrap().unwrap().expose(), &w[1..]),
            w => store.set(KEY, &Secret::new(w)).unwrap(),
        }
        return;
    }
    let _allein = NACHEINANDER.lock().unwrap_or_else(|e| e.into_inner());
    let als = |wer: &str, wert: &str| {
        let ok = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["zugaenge_der_benutzer_sind_getrennt", "--exact"])
            .env("SPORTPULT_TEST_BENUTZER", wer)
            .env("SPORTPULT_TEST_WERT", wert)
            .status()
            .unwrap()
            .success();
        assert!(ok, "Benutzer {wer}, Wert {wert:?}");
    };
    als("1", "von-ben");
    als("997", "");
    als("997", "von-anna");
    als("1", "=von-ben");
    als("997", "=von-anna");
    zugaenge_loeschen("997", &[KEY]).unwrap();
    als("997", "");
    als("1", "=von-ben");
    default_store(&verbindung()).delete(KEY).unwrap();
}
