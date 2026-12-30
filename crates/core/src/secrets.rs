//! Secret-Handling (Grundlage ab M0).
//!
//! Regeln:
//! - Secrets (API-Keys, Tokens) liegen nur lokal: primaer im OS-Keychain,
//!   Fallback in der lokalen SQLite-Tabelle `secret_store`.
//! - Niemals im Repo, niemals in Commits, niemals in Logs.
//! - `Secret` ist in Debug/Display redacted, der Wert wird nie ausgegeben.

use rusqlite::Connection;

/// Service-Name im OS-Keychain.
pub const KEYCHAIN_SERVICE: &str = "app.sportpult";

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
pub struct KeyringSecretStore;

impl KeyringSecretStore {
    fn entry(key: &str) -> Result<keyring::Entry, SecretError> {
        Ok(keyring::Entry::new(KEYCHAIN_SERVICE, key)?)
    }

    /// Prueft per Set/Get/Delete-Roundtrip, ob der OS-Keychain in dieser
    /// Umgebung wirklich funktioniert: set ueber ein Entry, get und delete
    /// ueber jeweils FRISCHE Entries (so nutzt die App den Store). Sonst
    /// Fallback auf SQLite. Hintergrund: ohne das Feature windows-native
    /// liefert keyring 3.x auf Windows set ok, aber get NoEntry bei frischem
    /// Entry, auch prozessuebergreifend (lokal geprueft 2026-12-14).
    pub fn available() -> bool {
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
        Self::entry(key)?.set_password(value.expose())?;
        Ok(())
    }

    fn get(&self, key: &str) -> Result<Option<Secret>, SecretError> {
        match Self::entry(key)?.get_password() {
            Ok(v) => Ok(Some(Secret::new(v))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn delete(&self, key: &str) -> Result<(), SecretError> {
        match Self::entry(key)?.delete_credential() {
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

/// Standard-Store (Issue #3, 3.8): OS-Keychain, sobald verfuegbar, sonst
/// SQLite-Fallback. Vorhandene Secrets aus der SQLite-Tabelle werden beim
/// ersten Wechsel in den Keychain uebernommen und dort entfernt, sobald alle
/// uebernommen wurden (best effort, nie geloggt). Konfiguration: keine Datei,
/// die Wahl ergibt sich aus der Umgebung (Keychain erreichbar ja/nein); siehe
/// README Abschnitt "Secret-Handling".
pub fn default_store(conn: &Connection) -> Box<dyn SecretStore + '_> {
    if KeyringSecretStore::available() {
        migrate_sqlite_secrets_to_keychain(conn);
        Box::new(GeteilterStore(KeyringSecretStore))
    } else {
        Box::new(SqliteSecretStore::new(conn))
    }
}

/// Uebernimmt alle Secrets aus `secret_store` in den OS-Keychain und entfernt
/// sie erst aus der Datenbank, wenn jeder einzelne Eintrag uebernommen wurde.
fn migrate_sqlite_secrets_to_keychain(conn: &Connection) {
    let rows: Vec<(String, String)> = match conn.prepare("SELECT key, value FROM secret_store") {
        Ok(mut stmt) => match stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))) {
            Ok(mapped) => mapped.filter_map(|r| r.ok()).collect(),
            Err(_) => return,
        },
        Err(_) => return,
    };
    let store = GeteilterStore(KeyringSecretStore);
    let mut all_ok = true;
    for (key, value) in &rows {
        if store.set(key, &Secret::new(value.clone())).is_err() {
            all_ok = false;
        }
    }
    if all_ok {
        let _ = conn.execute("DELETE FROM secret_store", []);
    }
}
