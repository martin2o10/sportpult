//! Secret-Handling (Grundlage ab M0).
//!
//! Regeln:
//! - Secrets (API-Keys, Tokens) liegen nur lokal: primaer im OS-Keychain,
//!   Fallback in der lokalen SQLite-Tabelle `secret_store`.
//! - Niemals im Repo, niemals in Commits, niemals in Logs.
//! - `Secret` ist in Debug/Display redacted, der Wert wird nie ausgegeben.

use std::sync::{Mutex, MutexGuard, OnceLock};

use rusqlite::Connection;

/// Service-Name im OS-Keychain.
pub const KEYCHAIN_SERVICE: &str = "app.sportpult";

/// Service-Name fuer die Zugaenge eines Benutzers. Ohne Kennung ist es der erste
/// Benutzer, seine Eintraege heissen wie vor der Benutzerverwaltung.
fn dienst_fuer(kennung: Option<&str>) -> String {
    match kennung {
        Some(k) => format!("{KEYCHAIN_SERVICE}.benutzer.{k}"),
        None => KEYCHAIN_SERVICE.to_string(),
    }
}

static DIENST: OnceLock<String> = OnceLock::new();

/// Legt einmal beim Start fest, wessen Zugaenge dieser Prozess benutzt.
pub fn benutzer_festlegen(kennung: Option<&str>) {
    let dienst = dienst_fuer(kennung);
    assert_eq!(DIENST.get_or_init(|| dienst.clone()), &dienst, "Benutzer steht schon fest");
}

#[derive(Debug, thiserror::Error)]
pub enum SecretError {
    #[error("SQLite-Fehler: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("Keychain-Fehler: {0}")]
    Keyring(#[from] keyring::Error),
}

/// Ein Secret, das sich nicht aus Versehen loggen laesst.
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Nur fuer die Uebergabe an Keychain oder SQLite. Niemals loggen.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

impl std::fmt::Display for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<redacted>")
    }
}

/// Abstraktion ueber den Ablageort eines Secrets.
pub trait SecretStore {
    fn set(&self, key: &str, value: &Secret) -> Result<(), SecretError>;
    fn get(&self, key: &str) -> Result<Option<Secret>, SecretError>;
    fn delete(&self, key: &str) -> Result<(), SecretError>;
}

/// Fallback: Ablage in der lokalen SQLite-Datenbank (Tabelle `secret_store`).
pub struct SqliteSecretStore<'a> {
    conn: &'a Connection,
}

impl<'a> SqliteSecretStore<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }
}

impl SecretStore for SqliteSecretStore<'_> {
    fn set(&self, key: &str, value: &Secret) -> Result<(), SecretError> {
        self.conn.execute(
            "INSERT INTO secret_store (key, value, backend) VALUES (?1, ?2, 'sqlite')
             ON CONFLICT(key) DO UPDATE SET
               value = excluded.value,
               backend = 'sqlite',
               updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
            rusqlite::params![key, value.expose()],
        )?;
        Ok(())
    }

    fn get(&self, key: &str) -> Result<Option<Secret>, SecretError> {
        let mut stmt = self
            .conn
            .prepare("SELECT value FROM secret_store WHERE key = ?1")?;
        let mut rows = stmt.query(rusqlite::params![key])?;
        match rows.next()? {
            Some(row) => Ok(Some(Secret::new(row.get::<_, String>(0)?))),
            None => Ok(None),
        }
    }

    fn delete(&self, key: &str) -> Result<(), SecretError> {
        self.conn.execute(
            "DELETE FROM secret_store WHERE key = ?1",
            rusqlite::params![key],
        )?;
        Ok(())
    }
}

/// Primaer: OS-Keychain (Windows Credential Manager, macOS Keychain, Linux Secret Service).
pub struct KeyringSecretStore {
    dienst: String,
}

impl KeyringSecretStore {
    fn entry(&self, key: &str) -> Result<keyring::Entry, SecretError> {
        Ok(keyring::Entry::new(&self.dienst, key)?)
    }

    /// Prueft per Set/Get/Delete-Roundtrip, ob der OS-Keychain in dieser
    /// Umgebung wirklich funktioniert: set ueber ein Entry, get und delete
    /// ueber jeweils FRISCHE Entries (so nutzt die App den Store). Sonst
    /// Fallback auf SQLite. Hintergrund: ohne das Feature windows-native
    /// liefert keyring 3.x auf Windows set ok, aber get NoEntry bei frischem
    /// Entry, auch prozessuebergreifend (lokal geprueft 2026-12-14).
    /// Nur unter der Sperre aufrufen, siehe SCHLUESSELBUND.
    fn available() -> bool {
        let probe = match keyring::Entry::new(KEYCHAIN_SERVICE, "__sportpult_probe__") {
            Ok(e) => e,
            Err(_) => return false,
        };
        if probe.set_password("probe").is_err() {
            return false;
        }
        let read_ok = keyring::Entry::new(KEYCHAIN_SERVICE, "__sportpult_probe__")
            .map(|e| matches!(e.get_password(), Ok(v) if v == "probe"))
            .unwrap_or(false);
        let _ = keyring::Entry::new(KEYCHAIN_SERVICE, "__sportpult_probe__")
            .map(|e| e.delete_credential());
        read_ok
    }
}

impl SecretStore for KeyringSecretStore {
    fn set(&self, key: &str, value: &Secret) -> Result<(), SecretError> {
        self.entry(key)?.set_password(value.expose())?;
        Ok(())
    }

    fn get(&self, key: &str) -> Result<Option<Secret>, SecretError> {
        match self.entry(key)?.get_password() {
            Ok(v) => Ok(Some(Secret::new(v))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn delete(&self, key: &str) -> Result<(), SecretError> {
        match self.entry(key)?.delete_credential() {
            Ok(()) => Ok(()),
            Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}

/// Windows erlaubt je Eintrag hoechstens 2560 Bytes in UTF-16, also 1280
/// Zeichen. OAuth-Tokens (JWT) sind oft laenger und werden darum geteilt:
/// der Haupteintrag nennt die Anzahl, die Teile liegen unter "<key>.teil<n>".
const TEIL_ZEICHEN: usize = 1000;
const TEIL_MARKE: &str = "sportpult-teile:";

/// Huelle um einen Store, die lange Werte aufteilt.
pub struct GeteilterStore<S: SecretStore>(pub S);

impl<S: SecretStore> GeteilterStore<S> {
    fn teile(&self, key: &str) -> Result<usize, SecretError> {
        Ok(self
            .0
            .get(key)?
            .and_then(|s| s.expose().strip_prefix(TEIL_MARKE).and_then(|n| n.parse().ok()))
            .unwrap_or(0))
    }
}

impl<S: SecretStore> SecretStore for GeteilterStore<S> {
    fn set(&self, key: &str, value: &Secret) -> Result<(), SecretError> {
        let alt = self.teile(key)?;
        let zeichen: Vec<char> = value.expose().chars().collect();
        let neu = if zeichen.len() <= TEIL_ZEICHEN {
            self.0.set(key, value)?;
            0
        } else {
            let teile: Vec<String> = zeichen.chunks(TEIL_ZEICHEN).map(|c| c.iter().collect()).collect();
            for (i, t) in teile.iter().enumerate() {
                self.0.set(&format!("{key}.teil{i}"), &Secret::new(t.clone()))?;
            }
            self.0.set(key, &Secret::new(format!("{TEIL_MARKE}{}", teile.len())))?;
            teile.len()
        };
        for i in neu..alt {
            self.0.delete(&format!("{key}.teil{i}"))?;
        }
        Ok(())
    }

    fn get(&self, key: &str) -> Result<Option<Secret>, SecretError> {
        let n = self.teile(key)?;
        if n == 0 {
            return self.0.get(key);
        }
        let mut wert = String::new();
        for i in 0..n {
            match self.0.get(&format!("{key}.teil{i}"))? {
                Some(t) => wert.push_str(t.expose()),
                None => return Ok(None),
            }
        }
        Ok(Some(Secret::new(wert)))
    }

    fn delete(&self, key: &str) -> Result<(), SecretError> {
        for i in 0..self.teile(key)? {
            self.0.delete(&format!("{key}.teil{i}"))?;
        }
        self.0.delete(key)
    }
}

/// Schuetzt den Schluesselbund: Abgleich und Oberflaeche greifen aus mehreren
/// Threads zu. Ohne Sperre loescht der eine den Probe-Eintrag, den der andere
/// gerade lesen will, und der haelt den Schluesselbund dann fuer nicht
/// erreichbar. Der Wert merkt sich, dass die Probe schon einmal geklappt hat.
static SCHLUESSELBUND: Mutex<bool> = Mutex::new(false);

fn sperre() -> MutexGuard<'static, bool> {
    SCHLUESSELBUND.lock().unwrap_or_else(|e| e.into_inner())
}

/// OS-Keychain, jeder Zugriff einzeln unter der Sperre. So liest auch niemand
/// einen geteilten Wert, der gerade erst zur Haelfte geschrieben ist.
struct GesperrterSchluesselbund;

/// Schluesselbund des laufenden Benutzers.
fn schluesselbund() -> GeteilterStore<KeyringSecretStore> {
    GeteilterStore(KeyringSecretStore { dienst: DIENST.get().cloned().unwrap_or_else(|| dienst_fuer(None)) })
}

/// Entfernt die Zugaenge eines anderen Benutzers aus dem Schluesselbund.
pub fn zugaenge_loeschen(kennung: &str, keys: &[&str]) -> Result<(), SecretError> {
    let mut erreichbar = sperre();
    if !*erreichbar {
        *erreichbar = KeyringSecretStore::available();
    }
    if !*erreichbar {
        // Dann lagen sie in seiner Datenbank.
        return Ok(());
    }
    let store = GeteilterStore(KeyringSecretStore { dienst: dienst_fuer(Some(kennung)) });
    keys.iter().try_for_each(|k| store.delete(k))
}

impl SecretStore for GesperrterSchluesselbund {
    fn set(&self, key: &str, value: &Secret) -> Result<(), SecretError> {
        let _sperre = sperre();
        schluesselbund().set(key, value)
    }

    fn get(&self, key: &str) -> Result<Option<Secret>, SecretError> {
        let _sperre = sperre();
        schluesselbund().get(key)
    }

    fn delete(&self, key: &str) -> Result<(), SecretError> {
        let _sperre = sperre();
        schluesselbund().delete(key)
    }
}

/// Standard-Store (Issue #3, 3.8): OS-Keychain, sobald verfuegbar, sonst
/// SQLite-Fallback. Vorhandene Secrets aus der SQLite-Tabelle werden in den
/// Keychain uebernommen und dort entfernt (best effort, nie geloggt).
/// Konfiguration: keine Datei, die Wahl ergibt sich aus der Umgebung (Keychain
/// erreichbar ja/nein); siehe README Abschnitt "Secret-Handling".
pub fn default_store(conn: &Connection) -> Box<dyn SecretStore + '_> {
    let mut erreichbar = sperre();
    if !*erreichbar {
        *erreichbar = KeyringSecretStore::available();
    }
    if *erreichbar {
        uebernehmen(conn, &schluesselbund());
        Box::new(GesperrterSchluesselbund)
    } else {
        Box::new(SqliteSecretStore::new(conn))
    }
}

/// Uebernimmt Secrets aus `secret_store` nach `ziel`. Jeder Eintrag verschwindet
/// aus der Datenbank, sobald er uebernommen ist. Bliebe er liegen, wuerde er
/// spaeter einen neueren Wert ueberschreiben.
pub fn uebernehmen(conn: &Connection, ziel: &dyn SecretStore) {
    let rows: Vec<(String, String)> = match conn.prepare("SELECT key, value FROM secret_store") {
        Ok(mut stmt) => match stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))) {
            Ok(mapped) => mapped.filter_map(|r| r.ok()).collect(),
            Err(_) => return,
        },
        Err(_) => return,
    };
    for (key, value) in rows {
        if ziel.set(&key, &Secret::new(value.clone())).is_ok() {
            let _ = conn.execute(
                "DELETE FROM secret_store WHERE key = ?1 AND value = ?2",
                rusqlite::params![key, value],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jeder_benutzer_hat_eigene_eintraege() {
        assert_eq!(dienst_fuer(None), "app.sportpult", "vorhandene Zugaenge bleiben auffindbar");
        assert_eq!(dienst_fuer(Some("2")), "app.sportpult.benutzer.2");
    }
}
