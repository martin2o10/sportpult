//! Tests fuer das Secret-Handling: Ablage, Redaction, Fallback.

use sportpult_core::db;
use sportpult_core::secrets::{GeteilterStore, Secret, SecretStore, SqliteSecretStore, default_store, uebernehmen};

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

/// Nimmt nur kurze Werte an, wie ein Schluesselbund, der einen Eintrag ablehnt.
struct NurKurze<'a>(SqliteSecretStore<'a>);

impl SecretStore for NurKurze<'_> {
    fn set(&self, key: &str, value: &Secret) -> Result<(), sportpult_core::secrets::SecretError> {
        if value.expose().len() > 5 {
            return Err(rusqlite::Error::InvalidQuery.into());
        }
        self.0.set(key, value)
    }
    fn get(&self, key: &str) -> Result<Option<Secret>, sportpult_core::secrets::SecretError> {
        self.0.get(key)
    }
    fn delete(&self, key: &str) -> Result<(), sportpult_core::secrets::SecretError> {
        self.0.delete(key)
    }
}

#[test]
fn uebernommene_zugaenge_verschwinden_einzeln_aus_der_datenbank() {
    let (von, nach) = (db::open_in_memory().unwrap(), db::open_in_memory().unwrap());
    let quelle = SqliteSecretStore::new(&von);
    quelle.set("a", &Secret::new("kurz")).unwrap();
    quelle.set("b", &Secret::new("viel zu lang")).unwrap();
    let ziel = NurKurze(SqliteSecretStore::new(&nach));
    uebernehmen(&von, &ziel);
    assert_eq!(ziel.get("a").unwrap().unwrap().expose(), "kurz");
    assert!(quelle.get("a").unwrap().is_none(), "uebernommen, also weg");
    assert_eq!(quelle.get("b").unwrap().unwrap().expose(), "viel zu lang", "nicht uebernommen, also noch da");
}
