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
Der Ordner originale enthaelt die Originaldateien aus Garmin.\r\n\
Zugaenge sind nicht enthalten, Garmin und Concept2 musst du neu verbinden.\r\n\r\n\
Zurueckspielen:\r\n\
1. Sportpult beenden.\r\n\
2. In Sportpult unter Verbindungen steht der Datenordner, unter Windows ist es %APPDATA%\\app.sportpult\r\n\
3. Dort sportpult.db-wal und sportpult.db-shm loeschen, falls vorhanden.\r\n\
4. sportpult.db und den Ordner originale aus dieser Datei dorthin kopieren.\r\n\
5. Sportpult starten.\r\n";

fn e2s(e: impl std::fmt::Display) -> String {
    e.to_string()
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
        .prepare("SELECT path FROM original_file WHERE path IS NOT NULL ORDER BY path")
        .map_err(e2s)?;
    let rows = stmt.query_map([], |r| r.get(0)).map_err(e2s)?;
    rows.collect::<Result<_, _>>().map_err(e2s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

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
}
