//! Tests fuer das Secret-Handling: Ablage, Redaction, Fallback.

use sportpult_core::db;
use sportpult_core::secrets::{GeteilterStore, Secret, SecretStore, SqliteSecretStore, default_store};

#[test]
fn sqlite_store_set_get_delete() {
    let conn = db::open_in_memory().unwrap();
    let store = SqliteSecretStore::new(&conn);
    assert!(store.get("garmin_token").unwrap().is_none());
    store
        .set("garmin_token", &Secret::new("testwert"))
        .unwrap();
    assert_eq!(
        store.get("garmin_token").unwrap().unwrap().expose(),
        "testwert"
    );
    store.delete("garmin_token").unwrap();
    assert!(store.get("garmin_token").unwrap().is_none());
}

#[test]
fn secret_wird_nie_ausgegeben() {
    let s = Secret::new("super-geheim");
    assert!(!format!("{:?}", s).contains("super-geheim"));
    assert!(!format!("{}", s).contains("super-geheim"));
}

#[test]
fn default_store_funktioniert() {
    let conn = db::open_in_memory().unwrap();
    let store = default_store(&conn);
    store.set("demo_key", &Secret::new("demo-wert")).unwrap();
    assert_eq!(
        store.get("demo_key").unwrap().unwrap().expose(),
        "demo-wert"
    );
    store.delete("demo_key").unwrap();
    assert!(store.get("demo_key").unwrap().is_none());
}

#[test]
fn lange_tokens_werden_geteilt_und_restlos_geloescht() {
    let conn = db::open_in_memory().unwrap();
    let anzahl = || -> i64 { conn.query_row("SELECT COUNT(*) FROM secret_store", [], |r| r.get(0)).unwrap() };
    let laengster = || -> i64 { conn.query_row("SELECT MAX(length(value)) FROM secret_store", [], |r| r.get(0)).unwrap() };
    let store = GeteilterStore(SqliteSecretStore::new(&conn));
    let lang: String = (0..2500).map(|i| char::from(b'a' + (i % 26) as u8)).collect();
    store.set("t", &Secret::new(lang.clone())).unwrap();
    assert_eq!(store.get("t").unwrap().unwrap().expose(), lang);
    assert!(laengster() <= 1280, "passt in den Windows-Anmeldespeicher");
    store.set("t", &Secret::new("kurz")).unwrap();
    assert_eq!(store.get("t").unwrap().unwrap().expose(), "kurz");
    assert_eq!(anzahl(), 1, "alte Teile sind weg");
    store.set("t", &Secret::new(lang)).unwrap();
    store.delete("t").unwrap();
    assert_eq!(anzahl(), 0);
}
