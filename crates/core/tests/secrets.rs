//! Tests fuer das Secret-Handling: Ablage, Redaction, Fallback.

use sportpult_core::db;
use sportpult_core::secrets::{Secret, SecretStore, SqliteSecretStore, default_store};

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
