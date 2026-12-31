//! Datensicherung: eine ZIP-Datei mit Datenbank und Originaldateien. Zugaenge
//! (Tokens, API-Keys) kommen bewusst nicht mit.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use sportpult_core::{db, rusqlite::Connection};
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

pub const ORIGINALE: &str = "originale";

const LIESMICH: &str = "Sicherung von Sportpult\r\n\r\n\
sportpult.db enthaelt alle Aktivitaeten, Analysen, Ziele und Plaene.\r\n\
Der Ordner originale enthaelt die Originaldateien und Gesundheitswerte aus Garmin.\r\n\
Zugaenge sind nicht enthalten, Garmin und Concept2 musst du neu verbinden.\r\n\r\n\
Zurueckspielen: in Sportpult unter Einstellungen auf Sicherung einspielen klicken.\r\n\r\n\
Von Hand geht es auch:\r\n\
1. Sportpult beenden.\r\n\
2. Datenordner oeffnen, unter Windows %APPDATA%\\app.sportpult, bei weiteren Benutzern darin benutzer\\2 und so weiter.\r\n\
3. Dort sportpult.db-wal und sportpult.db-shm loeschen, falls vorhanden.\r\n\
4. sportpult.db und den Ordner originale aus dieser Datei dorthin kopieren.\r\n\
5. Sportpult starten.\r\n";

fn e2s(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Vorgeschlagener Dateiname, mit dem Namen des Benutzers, falls er einen hat.
pub fn dateiname(wer: &str, tag: chrono::NaiveDate) -> String {
    let wer: String = wer.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    let teil = if wer.is_empty() { String::new() } else { format!("{wer}-") };
    format!("Sportpult-Sicherung-{teil}{}.zip", tag.format("%Y-%m-%d"))
}

/// Schreibt die Sicherung nach `ziel`. Erst unter einem Zwischennamen, damit
/// ein Abbruch keine halbe Datei unter dem richtigen Namen hinterlaesst.
pub fn schreiben(conn: &Connection, daten: &Path, ziel: &Path) -> Result<u64, String> {
    let kopie = daten.join("sicherung.tmp.db");
    let _ = fs::remove_file(&kopie);
    let teil = PathBuf::from(format!("{}.teil", ziel.display()));
    let ergebnis = (|| {
        conn.execute("VACUUM INTO ?1", [kopie.to_string_lossy()]).map_err(e2s)?;
        ohne_zugaenge(&kopie)?;
        let mut zip = zip::ZipWriter::new(File::create(&teil).map_err(e2s)?);
        let klein = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .large_file(true);
        // Originale sind bereits ZIP-Dateien.
        let roh = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        zip.start_file("LIESMICH.txt", klein).map_err(e2s)?;
        zip.write_all(LIESMICH.as_bytes()).map_err(e2s)?;
        zip.start_file(db::DB_FILE_NAME, klein).map_err(e2s)?;
        io::copy(&mut File::open(&kopie).map_err(e2s)?, &mut zip).map_err(e2s)?;
        for datei in originale(conn)? {
            let pfad = daten.join(ORIGINALE).join(&datei);
            let Ok(mut f) = File::open(&pfad) else { continue };
            zip.start_file(format!("{ORIGINALE}/{datei}"), roh).map_err(e2s)?;
            io::copy(&mut f, &mut zip).map_err(e2s)?;
        }
        zip.finish().map_err(e2s)?.sync_all().map_err(e2s)?;
        fs::rename(&teil, ziel).map_err(e2s)?;
        fs::metadata(ziel).map(|m| m.len()).map_err(e2s)
    })();
    let _ = fs::remove_file(&kopie);
    if ergebnis.is_err() {
        let _ = fs::remove_file(&teil);
    }
    ergebnis
}

/// Leert die Tabelle der Zugaenge in der Kopie. VACUUM entfernt die Werte auch
/// aus den freigegebenen Seiten der Datei.
fn ohne_zugaenge(kopie: &Path) -> Result<(), String> {
    let c = Connection::open(kopie).map_err(e2s)?;
    c.execute_batch("DELETE FROM secret_store; VACUUM;").map_err(e2s)
}

fn originale(conn: &Connection) -> Result<Vec<String>, String> {
    let mut stmt = conn
        .prepare("SELECT path FROM original_file WHERE path IS NOT NULL UNION SELECT path FROM gesundheit_abruf WHERE path IS NOT NULL ORDER BY path")
        .map_err(e2s)?;
    let rows = stmt.query_map([], |r| r.get(0)).map_err(e2s)?;
    rows.collect::<Result<_, _>>().map_err(e2s)
}

// --- Einspielen ----------------------------------------------------------------

/// Ausgepackte Sicherung, die beim naechsten Start eingesetzt wird. Die laufende
/// App haelt die Datenbank offen und kann sie nicht selbst ersetzen.
const WARTET: &str = "einspielen";
const FERTIG: &str = "fertig";

/// Packt eine Sicherung nach `<daten>/einspielen` aus und prueft sie. Liefert,
/// was darin steht. Erst `freigeben` macht sie fuer den naechsten Start gueltig.
pub fn auspacken(daten: &Path, zip: &Path) -> Result<serde_json::Value, String> {
    let ordner = daten.join(WARTET);
    let _ = fs::remove_dir_all(&ordner);
    fs::create_dir_all(&ordner).map_err(e2s)?;
    let ergebnis = (|| {
        let mut zip = zip::ZipArchive::new(File::open(zip).map_err(e2s)?).map_err(|_| "Das ist keine Sicherung von Sportpult".to_string())?;
        let mut mit_db = false;
        for i in 0..zip.len() {
            let mut f = zip.by_index(i).map_err(e2s)?;
            // Nur bekannte Inhalte, und nie an einen Ort ausserhalb des Ordners.
            let Some(name) = f.enclosed_name() else { continue };
            let db = name == Path::new(db::DB_FILE_NAME);
            if f.is_dir() || !(db || name.starts_with(ORIGINALE)) {
                continue;
            }
            mit_db |= db;
            let ziel = ordner.join(&name);
            fs::create_dir_all(ziel.parent().unwrap_or(&ordner)).map_err(e2s)?;
            io::copy(&mut f, &mut File::create(&ziel).map_err(e2s)?).map_err(e2s)?;
        }
        if !mit_db {
            return Err("Das ist keine Sicherung von Sportpult".to_string());
        }
        let c = Connection::open(ordner.join(db::DB_FILE_NAME)).map_err(e2s)?;
        let kaputt = |_| "Die Datenbank in der Sicherung ist beschädigt".to_string();
        let ok: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).map_err(kaputt)?;
        if ok != "ok" {
            return Err("Die Datenbank in der Sicherung ist beschädigt".into());
        }
        let stand: usize = c.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(e2s)?;
        if stand > sportpult_core::migrations::ANZAHL {
            return Err("Die Sicherung stammt aus einer neueren Version von Sportpult. Bitte zuerst Sportpult aktualisieren".into());
        }
        let zahl = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap_or(0);
        Ok(serde_json::json!({
            "activities": zahl("SELECT COUNT(*) FROM activity"), "goals": zahl("SELECT COUNT(*) FROM goals"),
            "plans": zahl("SELECT COUNT(*) FROM training_plan_text WHERE deleted_at IS NULL"),
            "newest": c.query_row("SELECT MAX(start_time) FROM activity", [], |r| r.get::<_, Option<String>>(0)).unwrap_or(None),
        }))
    })();
    if ergebnis.is_err() {
        let _ = fs::remove_dir_all(&ordner);
    }
    ergebnis
}

pub fn freigeben(daten: &Path) -> Result<(), String> {
    if !daten.join(WARTET).join(db::DB_FILE_NAME).exists() {
        return Err("Bitte die Sicherung noch einmal auswählen".into());
    }
    fs::write(daten.join(WARTET).join(FERTIG), "").map_err(e2s)
}

/// Beim Start, bevor die Datenbank offen ist: setzt eine freigegebene Sicherung
/// ein. Der bisherige Stand liegt danach im Ordner `kopien`, Zugaenge bleiben.
pub fn einsetzen(daten: &Path) -> Result<bool, String> {
    let ordner = daten.join(WARTET);
    if !ordner.join(FERTIG).exists() {
        // Ausgepackt, aber nicht bestaetigt.
        let _ = fs::remove_dir_all(&ordner);
        return Ok(false);
    }
    let (neu, jetzt) = (ordner.join(db::DB_FILE_NAME), daten.join(db::DB_FILE_NAME));
    if neu.exists() {
        if jetzt.exists() {
            db::kopie_anlegen(&jetzt, "vor-einspielen").map_err(e2s)?;
            let c = Connection::open(&neu).map_err(e2s)?;
            c.execute("ATTACH ?1 AS alt", [jetzt.to_string_lossy()]).map_err(e2s)?;
            c.execute_batch("INSERT OR REPLACE INTO main.secret_store SELECT * FROM alt.secret_store; DETACH alt;").map_err(e2s)?;
        }
        for endung in ["-wal", "-shm"] {
            let _ = fs::remove_file(daten.join(format!("{}{endung}", db::DB_FILE_NAME)));
        }
        fs::rename(&neu, &jetzt).map_err(e2s)?;
    }
    let von = ordner.join(ORIGINALE);
    for jahr in fs::read_dir(&von).into_iter().flatten().flatten() {
        let nach = daten.join(ORIGINALE).join(jahr.file_name());
        fs::create_dir_all(&nach).map_err(e2s)?;
        for f in fs::read_dir(jahr.path()).into_iter().flatten().flatten() {
            fs::rename(f.path(), nach.join(f.file_name())).map_err(e2s)?;
        }
    }
    fs::remove_dir_all(&ordner).map_err(e2s)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn dateiname_nennt_den_benutzer() {
        let tag = chrono::NaiveDate::from_ymd_opt(2026, 1, 2).unwrap();
        assert_eq!(dateiname("", tag), "Sportpult-Sicherung-2026-01-02.zip");
        assert_eq!(dateiname("Zoë/M: x", tag), "Sportpult-Sicherung-Zoë-M--x-2026-01-02.zip");
    }

    #[test]
    fn sicherung_enthaelt_daten_und_originale_aber_keine_zugaenge() {
        let dir = std::env::temp_dir().join(format!("sportpult-sicherung-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let conn = db::open(&dir.join(db::DB_FILE_NAME)).unwrap();
        conn.execute_batch(
            "INSERT INTO app_meta (key, value) VALUES ('probe', 'da');
             INSERT INTO secret_store (key, value) VALUES ('garmin_access_token', 'GEHEIM-4711');
             INSERT INTO original_file (source, external_id, path) VALUES ('garmin', '1', '2026/1.zip'), ('garmin', '2', NULL);",
        )
        .unwrap();
        fs::create_dir_all(dir.join("originale/2026")).unwrap();
        fs::write(dir.join("originale/2026/1.zip"), b"FIT").unwrap();

        let ziel = dir.join("sicherung.zip");
        assert!(schreiben(&conn, &dir, &ziel).unwrap() > 0);

        let mut zip = zip::ZipArchive::new(File::open(&ziel).unwrap()).unwrap();
        let mut original = String::new();
        zip.by_name("originale/2026/1.zip").unwrap().read_to_string(&mut original).unwrap();
        assert_eq!(original, "FIT");
        let mut inhalt = Vec::new();
        zip.by_name("sportpult.db").unwrap().read_to_end(&mut inhalt).unwrap();
        assert!(!inhalt.windows(11).any(|w| w == b"GEHEIM-4711"));
        fs::write(dir.join("zurueck.db"), &inhalt).unwrap();
        let wert: String = db::open(&dir.join("zurueck.db"))
            .unwrap()
            .query_row("SELECT value FROM app_meta WHERE key = 'probe'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(wert, "da");
        assert!(!dir.join("sicherung.tmp.db").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sicherung_laesst_sich_einspielen() {
        let dir = std::env::temp_dir().join(format!("sportpult-einspielen-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let pfad = dir.join(db::DB_FILE_NAME);
        let ziel = dir.join("sicherung.zip");
        {
            let conn = db::open(&pfad).unwrap();
            conn.execute_batch(
                "INSERT INTO goals (title, type) VALUES ('Mein Ziel', 'direction');
                 INSERT INTO secret_store (key, value) VALUES ('probe', 'alt');
                 INSERT INTO original_file (source, external_id, path) VALUES ('garmin', '1', '2026/1.zip');",
            )
            .unwrap();
            fs::create_dir_all(dir.join("originale/2026")).unwrap();
            fs::write(dir.join("originale/2026/1.zip"), b"FIT").unwrap();
            schreiben(&conn, &dir, &ziel).unwrap();
            // Danach geht etwas verloren, und der Zugang wechselt.
            conn.execute_batch("DELETE FROM goals; UPDATE secret_store SET value = 'neu';").unwrap();
        }
        fs::remove_file(dir.join("originale/2026/1.zip")).unwrap();

        assert_eq!(auspacken(&dir, &ziel).unwrap()["goals"], 1);
        assert!(!einsetzen(&dir).unwrap(), "ohne Bestaetigung passiert nichts");
        auspacken(&dir, &ziel).unwrap();
        freigeben(&dir).unwrap();
        assert!(einsetzen(&dir).unwrap());
        let conn = db::open(&pfad).unwrap();
        let wert = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap();
        assert_eq!(wert("SELECT title FROM goals"), "Mein Ziel");
        assert_eq!(wert("SELECT value FROM secret_store"), "neu", "Zugaenge bleiben die aktuellen");
        assert_eq!(fs::read(dir.join("originale/2026/1.zip")).unwrap(), b"FIT");
        assert_eq!(fs::read_dir(dir.join(db::KOPIEN)).unwrap().count(), 1);
        assert!(!einsetzen(&dir).unwrap());
        // Etwas anderes als eine Sicherung aendert nichts.
        fs::write(dir.join("falsch.zip"), b"kein Zip").unwrap();
        assert!(auspacken(&dir, &dir.join("falsch.zip")).is_err());
        drop(conn);
        let _ = fs::remove_dir_all(&dir);
    }
}
