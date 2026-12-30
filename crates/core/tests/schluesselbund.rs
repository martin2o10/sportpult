//! Schluesselbund von Windows, gleichzeitig aus mehreren Threads genutzt: so
//! greifen Abgleich und Oberflaeche zu. Laeuft in der CI auf Windows.
#![cfg(windows)]

use sportpult_core::secrets::{default_store, Secret};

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
