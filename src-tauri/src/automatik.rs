//! Automatische Sicherung in einen Ordner, den der Nutzer einmal waehlt. Laeuft mit
//! dem Zeitplaner; was nicht klappt, wird stuendlich nachgeholt und angezeigt.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, Months, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use crate::sicherung::{self, Arten};
use crate::{app_meta_get, app_meta_set, basis_ordner, benutzer, daten_ordner, eigene_verbindung, state_conn, AppState};

const EINSTELLUNG: &str = "auto_sicherung";
const ZULETZT: &str = "auto_sicherung_zuletzt";
const FEHLER: &str = "auto_sicherung_fehler";
/// So viele automatische Sicherungen bleiben im Ordner.
pub const BEHALTEN: usize = 5;
const ANFANG: &str = "Sportpult-Automatisch-";

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Intervall {
    Taeglich,
    #[default]
    Woechentlich,
    Monatlich,
}

impl Intervall {
    fn naechste(self, zuletzt: NaiveDate) -> NaiveDate {
        match self {
            Self::Taeglich => zuletzt + chrono::Duration::days(1),
            Self::Woechentlich => zuletzt + chrono::Duration::days(7),
            Self::Monatlich => zuletzt.checked_add_months(Months::new(1)).unwrap_or(zuletzt),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Automatik {
    pub an: bool,
    pub ordner: String,
    pub intervall: Intervall,
    pub arten: Arten,
}

fn laden(conn: &sportpult_core::rusqlite::Connection) -> Automatik {
    app_meta_get(conn, EINSTELLUNG).and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default()
}

fn tag(zeit: Option<String>) -> Option<NaiveDate> {
    zeit.and_then(|z| DateTime::parse_from_rfc3339(&z).ok()).map(|t| t.with_timezone(&Local).date_naive())
}

/// Nummer im Namen, damit gleich heissende Benutzer sich nichts ueberschreiben.
fn anfang(wer: &str, nummer: u32) -> String {
    let wer: String = wer.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    let nr = if nummer == 1 { String::new() } else { nummer.to_string() };
    let teil = [wer, nr].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("-");
    if teil.is_empty() { ANFANG.into() } else { format!("{ANFANG}{teil}-") }
}

/// Loescht die aeltesten, aber nur Dateien, deren Name genau passt.
fn aufraeumen(ordner: &Path, anfang: &str) {
    let mut eigene: Vec<PathBuf> = fs::read_dir(ordner)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
            name.strip_prefix(anfang).and_then(|r| r.strip_suffix(".zip")).is_some_and(|d| d.len() == 10 && NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok())
        })
        .collect();
    eigene.sort();
    for alt in eigene.iter().rev().skip(BEHALTEN) {
        let _ = fs::remove_file(alt);
    }
}

fn sichern(app: &AppHandle, a: &Automatik) -> Result<u64, String> {
    let ordner = Path::new(&a.ordner);
    // Nicht anlegen: fehlt die Festplatte, landete die Sicherung sonst woanders.
    if !ordner.is_dir() {
        return Err(format!("Der Ordner „{}“ ist gerade nicht erreichbar. Ist die Festplatte angeschlossen?", a.ordner));
    }
    let state = app.state::<AppState>();
    let nummer = state.benutzer;
    let anfang = anfang(benutzer::Liste::laden(&basis_ordner(app)?).name(nummer), nummer);
    let _nur_einer = state.sync_lock.lock().unwrap_or_else(|e| e.into_inner());
    let conn = eigene_verbindung(app)?;
    let ziel = ordner.join(format!("{anfang}{}.zip", Local::now().format("%Y-%m-%d")));
    let bytes = sicherung::schreiben(&conn, &daten_ordner(app)?, &ziel, &a.arten).map_err(|e| {
        eprintln!("Automatische Sicherung: {e}");
        format!("In den Ordner „{}“ ließ sich nicht schreiben. Ist dort genug Platz, und darfst du dort Dateien speichern?", a.ordner)
    })?;
    aufraeumen(ordner, &anfang);
    Ok(bytes)
}

fn ausfuehren(app: &AppHandle, a: &Automatik) -> Result<u64, String> {
    let r = sichern(app, a);
    let conn = eigene_verbindung(app)?;
    if r.is_ok() {
        let jetzt = Utc::now().to_rfc3339();
        app_meta_set(&conn, ZULETZT, &jetzt);
        app_meta_set(&conn, "last_backup", &jetzt);
    }
    app_meta_set(&conn, FEHLER, r.as_ref().err().map_or("", |e| e.as_str()));
    let _ = app.emit("sicherung", ());
    r
}

/// Vom Zeitplaner, stuendlich und beim Start.
pub fn pruefen(app: &AppHandle) {
    let Ok(conn) = eigene_verbindung(app) else { return };
    let (a, zuletzt) = (laden(&conn), tag(app_meta_get(&conn, ZULETZT)));
    let nachholen = app_meta_get(&conn, FEHLER).is_some_and(|f| !f.is_empty());
    drop(conn);
    if a.an && (nachholen || zuletzt.map_or(true, |z| a.intervall.naechste(z) <= Local::now().date_naive())) {
        let _ = ausfuehren(app, &a);
    }
}

#[tauri::command]
pub fn backup_auto_get(app: AppHandle) -> Result<Value, String> {
    let conn = state_conn(&app)?;
    let (a, zuletzt) = (laden(&conn), app_meta_get(&conn, ZULETZT));
    let naechste = tag(zuletzt.clone()).map(|z| a.intervall.naechste(z));
    let fehler = app_meta_get(&conn, FEHLER).filter(|f| a.an && !f.is_empty());
    // Erst nach ein paar Tagen auch auf "Heute", eine Festplatte fehlt schon mal.
    let dringend = fehler.is_some() && naechste.map_or(true, |n| n + chrono::Duration::days(3) <= Local::now().date_naive());
    Ok(json!({"einstellung": a, "zuletzt": zuletzt, "naechste": naechste, "fehler": fehler, "dringend": dringend, "behalten": BEHALTEN}))
}

/// Laesst den Ordner waehlen. null, wenn der Nutzer abbricht.
#[tauri::command]
pub async fn backup_auto_folder(app: AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    tauri::async_runtime::spawn_blocking(move || {
        let Some(p) = app.dialog().file().set_title("Ordner für die Sicherungen wählen").blocking_pick_folder() else { return Ok(None) };
        let p = p.into_path().map_err(|e| e.to_string())?;
        if p.starts_with(basis_ordner(&app)?) {
            return Err("Das ist der Datenordner von Sportpult. Wähle bitte einen anderen Ordner, am besten auf einer anderen Festplatte.".into());
        }
        Ok(Some(p.display().to_string()))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Speichert die Wahl. Ist etwas neu, wird sofort gesichert: so zeigt sich
/// gleich, ob es klappt. Liefert die Groesse oder null.
#[tauri::command]
pub async fn backup_auto_set(app: AppHandle, settings: Automatik) -> Result<Option<u64>, String> {
    if settings.an && !settings.arten.etwas() {
        return Err("Wähle mindestens eines aus, das gesichert werden soll.".into());
    }
    if settings.an && settings.ordner.is_empty() {
        return Err("Wähle zuerst einen Ordner.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let conn = eigene_verbindung(&app)?;
        let alt = laden(&conn);
        app_meta_set(&conn, EINSTELLUNG, &serde_json::to_string(&settings).map_err(|e| e.to_string())?);
        drop(conn);
        if settings.an && (!alt.an || alt.ordner != settings.ordner || alt.arten != settings.arten) {
            return ausfuehren(&app, &settings).map(Some);
        }
        Ok(None)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn backup_auto_now(app: AppHandle) -> Result<u64, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let a = laden(&*state_conn(&app)?);
        ausfuehren(&app, &a)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn naechster_termin() {
        let d = |s: &str| s.parse::<NaiveDate>().unwrap();
        assert_eq!(Intervall::Taeglich.naechste(d("2026-02-28")), d("2026-03-01"));
        assert_eq!(Intervall::Woechentlich.naechste(d("2026-12-28")), d("2027-01-04"));
        assert_eq!(Intervall::Monatlich.naechste(d("2026-01-31")), d("2026-02-28"));
        let a: Automatik = serde_json::from_str(r#"{"an":true,"ordner":"x"}"#).unwrap();
        assert!(a.intervall == Intervall::Woechentlich && a.arten == Arten::default());
    }

    #[test]
    fn raeumt_nur_eigene_alte_auf() {
        let dir = std::env::temp_dir().join(format!("sportpult-automatik-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let fremd = ["Sportpult-Automatisch-Anna-2-2020-01-01.zip", "Sportpult-Sicherung-2020-01-01.zip", "Sportpult-Automatisch-2020-01-01-Kopie.zip", "Urlaub.zip"];
        for n in fremd.iter().map(|s| s.to_string()).chain((1..=7).map(|i| format!("Sportpult-Automatisch-2026-01-0{i}.zip"))) {
            fs::write(dir.join(n), "").unwrap();
        }
        assert_eq!((anfang("", 1).as_str(), anfang("Anna", 2).as_str(), anfang("Zoë M.", 1).as_str()), ("Sportpult-Automatisch-", "Sportpult-Automatisch-Anna-2-", "Sportpult-Automatisch-Zoë-M--"));
        aufraeumen(&dir, &anfang("", 1));
        assert!(fremd.iter().all(|n| dir.join(n).exists()));
        assert!(!dir.join("Sportpult-Automatisch-2026-01-02.zip").exists() && dir.join("Sportpult-Automatisch-2026-01-03.zip").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
