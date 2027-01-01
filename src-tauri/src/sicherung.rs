//! Datensicherung: eine ZIP-Datei mit Datenbank und Originaldateien. Zugaenge
//! (Tokens, API-Keys) kommen bewusst nicht mit.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sportpult_core::{db, rusqlite::Connection};
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

pub const ORIGINALE: &str = "originale";

/// Eine Teilsicherung hat einen anderen Dateinamen: fruehere Versionen wuerden
/// sie sonst fuer vollstaendig halten und alles Uebrige loeschen.
const TEIL_DB: &str = "sportpult-teil.db";
const INHALT: &str = "inhalt.json";

/// Was eine Sicherung enthaelt.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Arten {
    pub training: bool,
    pub gesundheit: bool,
    /// Ziele, Plan, Profil, Schwachstellen und Einstellungen
    pub plan: bool,
    pub originale: bool,
}

impl Default for Arten {
    fn default() -> Self {
        Self { training: true, gesundheit: true, plan: true, originale: true }
    }
}

const TRAINING: &[&str] = &[
    "activity", "activity_analysis", "activity_history", "activity_samples", "activity_source_link", "aktivitaet_eigen", "chat_message", "datei_auswertung", "erg_detail",
    "exercise", "exercise_alias", "guidelines", "insight", "merge_review", "original_fehler", "original_file", "plausibel", "raw_payload", "raw_payload_history", "source_priority",
    "strength_set", "sync_state",
];
const GESUNDHEIT: &[&str] = &["daily_health", "gesundheit_abruf", "gesundheit_tag", "gesundheit_verlauf"];
const PLAN: &[&str] = &["app_meta", "goals", "plan_feedback", "planned_workouts", "schwachstelle", "schwachstelle_eintrag", "training_plan_text", "uebung_wunsch", "ziel_strecke"];
/// Verweise zwischen Training und Plan: Tabelle, Spalte, Ziel, woran man das Ziel
/// wiedererkennt. Nummern koennen auf einem anderen PC anders lauten.
const VERWEISE: [(&str, &str, &str, &str, bool); 3] = [
    ("planned_workouts", "activity_id", "activity", "start_time", false),
    ("schwachstelle_eintrag", "activity_id", "activity", "start_time", false),
    ("aktivitaet_eigen", "goal_id", "goals", "title", true),
];

impl Arten {
    pub fn etwas(&self) -> bool {
        self.training || self.gesundheit || self.plan || self.originale
    }

    fn ganze_datenbank(&self) -> bool {
        self.training && self.gesundheit && self.plan
    }

    fn tabellen(&self, drin: bool) -> Vec<&'static str> {
        [(self.training, TRAINING), (self.gesundheit, GESUNDHEIT), (self.plan, PLAN)].into_iter().filter(|(an, _)| *an == drin).flat_map(|(_, t)| t.iter().copied()).collect()
    }
}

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
pub fn schreiben(conn: &Connection, daten: &Path, ziel: &Path, arten: &Arten) -> Result<u64, String> {
    let kopie = daten.join("sicherung.tmp.db");
    let _ = fs::remove_file(&kopie);
    let teil = PathBuf::from(format!("{}.teil", ziel.display()));
    let ergebnis = (|| {
        conn.execute("VACUUM INTO ?1", [kopie.to_string_lossy()]).map_err(e2s)?;
        reduzieren(&kopie, arten)?;
        let mut zip = zip::ZipWriter::new(File::create(&teil).map_err(e2s)?);
        let klein = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .large_file(true);
        // Originale sind bereits ZIP-Dateien.
        let roh = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        zip.start_file("LIESMICH.txt", klein).map_err(e2s)?;
        zip.write_all(LIESMICH.as_bytes()).map_err(e2s)?;
        zip.start_file(INHALT, klein).map_err(e2s)?;
        zip.write_all(serde_json::to_string(arten).map_err(e2s)?.as_bytes()).map_err(e2s)?;
        zip.start_file(if arten.ganze_datenbank() { db::DB_FILE_NAME } else { TEIL_DB }, klein).map_err(e2s)?;
        io::copy(&mut File::open(&kopie).map_err(e2s)?, &mut zip).map_err(e2s)?;
        for datei in if arten.originale { originale(conn)? } else { Vec::new() } {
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

/// Leert in der Kopie die Zugaenge und alles nicht Gewuenschte. VACUUM entfernt
/// die Werte auch aus den freigegebenen Seiten der Datei.
fn reduzieren(kopie: &Path, arten: &Arten) -> Result<(), String> {
    let c = Connection::open(kopie).map_err(e2s)?;
    c.pragma_update(None, "foreign_keys", "OFF").map_err(e2s)?;
    if !arten.ganze_datenbank() {
        bezug(&c, "main.sicherung_bezug", "main")?;
        for t in arten.tabellen(false) {
            c.execute_batch(&format!("DELETE FROM {t};")).map_err(e2s)?;
        }
    }
    c.execute_batch("DELETE FROM secret_store; VACUUM;").map_err(e2s)
}

/// Merkt sich zu jeder Nummer, wofuer sie steht.
fn bezug(c: &Connection, tabelle: &str, von: &str) -> Result<(), String> {
    c.execute_batch(&format!(
        "CREATE TABLE {tabelle} AS SELECT 'activity' AS art, id, start_time AS kennung FROM {von}.activity UNION ALL SELECT 'goals', id, title FROM {von}.goals;"
    ))
    .map_err(e2s)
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
            let db = name == Path::new(db::DB_FILE_NAME) || name == Path::new(TEIL_DB);
            if f.is_dir() || !(db || name == Path::new(INHALT) || name.starts_with(ORIGINALE)) {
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
        let arten = inhalt(&ordner);
        let c = Connection::open(ordner.join(if ordner.join(TEIL_DB).exists() { TEIL_DB } else { db::DB_FILE_NAME })).map_err(e2s)?;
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
            "arten": arten, "ganz": arten.ganze_datenbank(),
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

/// Ohne Angabe ist es eine Sicherung aus einer frueheren Version, also alles.
fn inhalt(ordner: &Path) -> Arten {
    fs::read_to_string(ordner.join(INHALT)).ok().and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default()
}

pub fn freigeben(daten: &Path) -> Result<(), String> {
    if !daten.join(WARTET).join(db::DB_FILE_NAME).exists() && !daten.join(WARTET).join(TEIL_DB).exists() {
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
    let teil = ordner.join(TEIL_DB);
    if teil.exists() {
        if jetzt.exists() {
            db::kopie_anlegen(&jetzt, "vor-einspielen").map_err(e2s)?;
        }
        teil_einsetzen(&jetzt, &teil, &inhalt(&ordner))?;
        fs::remove_file(&teil).map_err(e2s)?;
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
    fehlende_vergessen(&jetzt, &daten.join(ORIGINALE))?;
    Ok(true)
}

/// Ersetzt nur die Tabellen, die in der Teilsicherung stecken. Ganz oder gar nicht.
fn teil_einsetzen(jetzt: &Path, teil: &Path, arten: &Arten) -> Result<(), String> {
    // Beide auf den Stand dieser Version bringen.
    drop(db::open(teil).map_err(e2s)?);
    let mut c = db::open(jetzt).map_err(e2s)?;
    c.pragma_update(None, "foreign_keys", "OFF").map_err(e2s)?;
    c.execute("ATTACH ?1 AS neu", [teil.to_string_lossy()]).map_err(e2s)?;
    bezug(&c, "temp.bezug_alt", "main")?;
    let tx = c.transaction().map_err(e2s)?;
    for t in arten.tabellen(true) {
        let spalten = tx
            .prepare(&format!("PRAGMA main.table_info({t})"))
            .and_then(|mut s| s.query_map([], |r| r.get::<_, String>(1))?.collect::<Result<Vec<_>, _>>())
            .map_err(e2s)?
            .join(", ");
        tx.execute_batch(&format!("DELETE FROM main.{t}; INSERT INTO main.{t} ({spalten}) SELECT {spalten} FROM neu.{t};")).map_err(e2s)?;
    }
    for (tabelle, spalte, ziel, kennung, im_training) in VERWEISE {
        let (kind, eltern) = if im_training { (arten.training, arten.plan) } else { (arten.plan, arten.training) };
        if kind == eltern {
            continue;
        }
        let karte = if kind { "neu.sicherung_bezug" } else { "temp.bezug_alt" };
        tx.execute_batch(&format!(
            "UPDATE main.{tabelle} SET {spalte} = (SELECT z.id FROM {karte} b JOIN main.{ziel} z ON z.{kennung} = b.kennung WHERE b.art = '{ziel}' AND b.id = {tabelle}.{spalte} LIMIT 1)
             WHERE {spalte} IS NOT NULL;"
        ))
        .map_err(e2s)?;
    }
    if tx.prepare("PRAGMA main.foreign_key_check").and_then(|mut s| s.exists([])).map_err(e2s)? {
        return Err("Die Teilsicherung passt nicht zu den vorhandenen Daten".into());
    }
    tx.commit().map_err(e2s)?;
    c.execute_batch("DETACH neu;").map_err(e2s)
}

/// Was laut Datenbank da sein soll, aber fehlt, holt die App so noch einmal.
fn fehlende_vergessen(db: &Path, originale: &Path) -> Result<(), String> {
    let c = Connection::open(db).map_err(e2s)?;
    for t in ["original_file", "gesundheit_abruf"] {
        let Ok(mut s) = c.prepare(&format!("SELECT rowid, path FROM {t} WHERE path IS NOT NULL")) else { continue };
        let weg: Vec<i64> = s
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
            .map_err(e2s)?
            .flatten()
            .filter(|(_, p)| !originale.join(p).exists())
            .map(|(id, _)| id)
            .collect();
        for id in weg {
            c.execute(&format!("DELETE FROM {t} WHERE rowid = ?1"), [id]).map_err(e2s)?;
        }
    }
    Ok(())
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
        assert!(schreiben(&conn, &dir, &ziel, &Arten::default()).unwrap() > 0);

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
            schreiben(&conn, &dir, &ziel, &Arten::default()).unwrap();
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

    #[test]
    fn jede_tabelle_gehoert_zu_einer_art() {
        let conn = db::open_in_memory().unwrap();
        let mut alle: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name != 'secret_store'")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        alle.sort();
        let mut bekannt = Arten::default().tabellen(true);
        bekannt.sort();
        assert_eq!(alle, bekannt);
    }

    #[test]
    fn teilsicherung_ersetzt_nur_ihren_teil() {
        let basis = std::env::temp_dir().join(format!("sportpult-teil-{}", std::process::id()));
        let _ = fs::remove_dir_all(&basis);
        let (a, b) = (basis.join("a"), basis.join("b"));
        let nur_plan = Arten { training: false, gesundheit: false, plan: true, originale: false };
        let ziel = basis.join("plan.zip");
        {
            let conn = db::open(&a.join(db::DB_FILE_NAME)).unwrap();
            conn.execute_batch(
                "INSERT INTO activity (id, start_time, duration_s, sport_type, source_master) VALUES (7, '2026-01-01T10:00:00Z', 60, 'running', 'garmin'), (8, '2026-01-02T10:00:00Z', 60, 'running', 'garmin');
                 INSERT INTO goals (id, title, type) VALUES (1, 'Aus A', 'direction');
                 INSERT INTO planned_workouts (planned_at, sport_type, activity_id) VALUES ('2026-01-01', 'running', 7), ('2026-01-02', 'running', 8);
                 INSERT INTO secret_store (key, value) VALUES ('probe', 'A');",
            )
            .unwrap();
            schreiben(&conn, &a, &ziel, &nur_plan).unwrap();
        }
        {
            // Anderer PC: dieselbe Aktivitaet hat eine andere Nummer, die 7 eine andere Bedeutung.
            let conn = db::open(&b.join(db::DB_FILE_NAME)).unwrap();
            conn.execute_batch(
                "INSERT INTO activity (id, start_time, duration_s, sport_type, source_master) VALUES (3, '2026-01-01T10:00:00Z', 60, 'running', 'garmin'), (7, '2025-01-01T10:00:00Z', 60, 'running', 'garmin');
                 INSERT INTO goals (id, title, type) VALUES (5, 'Aus B', 'direction');
                 INSERT INTO aktivitaet_eigen (activity_id, goal_id, notiz) VALUES (3, 5, 'bleibt');
                 INSERT INTO daily_health (date, source) VALUES ('2026-01-01', 'garmin');
                 INSERT INTO original_file (source, external_id, path) VALUES ('garmin', '1', '2026/fehlt.zip');
                 INSERT INTO secret_store (key, value) VALUES ('probe', 'B');",
            )
            .unwrap();
        }
        let r = auspacken(&b, &ziel).unwrap();
        assert!(r["ganz"] == false && r["arten"]["plan"] == true && r["arten"]["training"] == false);
        freigeben(&b).unwrap();
        assert!(einsetzen(&b).unwrap());
        let conn = db::open(&b.join(db::DB_FILE_NAME)).unwrap();
        let text = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, Option<String>>(0)).unwrap().unwrap_or_default();
        assert_eq!(text("SELECT group_concat(title) FROM goals"), "Aus A");
        assert_eq!(text("SELECT group_concat(COALESCE(activity_id, '-')) FROM (SELECT activity_id FROM planned_workouts ORDER BY planned_at)"), "3,-");
        assert_eq!(text("SELECT notiz || COALESCE(goal_id, '-') FROM aktivitaet_eigen"), "bleibt-");
        assert_eq!(text("SELECT (SELECT COUNT(*) FROM activity) || '/' || (SELECT COUNT(*) FROM daily_health) || '/' || (SELECT COUNT(*) FROM original_file)"), "2/1/0");
        assert_eq!(text("SELECT value FROM secret_store"), "B");
        drop(conn);
        let _ = fs::remove_dir_all(&basis);
    }
}
