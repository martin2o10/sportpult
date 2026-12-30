//! Sichert Garmins Originaldateien, neueste zuerst. Eine einzelne Datei, die
//! Garmin nicht herausgibt, wird uebersprungen und spaeter erneut versucht.

use std::path::Path;
use std::time::Duration;

use sportpult_core::rusqlite::{params, Connection};

use crate::garmin::{Datei, GarminConnector};

/// So viele Absagen in Folge heissen: es liegt nicht an der einzelnen Datei.
const ABBRUCH_NACH: usize = 3;

/// Holt bis zu `n` fehlende Dateien nach `basis`. Liefert, wie viele bearbeitet
/// wurden; 0 heisst, es ist nichts mehr zu holen.
pub fn paket(conn: &Connection, garmin: &GarminConnector, basis: &Path, n: usize, pause: Duration) -> Result<usize, String> {
    let offen: Vec<(String, String)> = conn
        .prepare(
            // Nach einer Absage erst am naechsten Tag wieder, nach fuenf nur noch monatlich.
            "SELECT l.external_id, substr(a.start_time, 1, 10) FROM activity_source_link l
             JOIN activity a ON a.id = l.activity_id
             LEFT JOIN original_file o ON o.source = l.source AND o.external_id = l.external_id
             LEFT JOIN original_fehler f ON f.source = l.source AND f.external_id = l.external_id
             WHERE l.source = 'garmin' AND l.missing_since IS NULL AND o.external_id IS NULL
               AND (f.external_id IS NULL OR julianday('now') - julianday(f.zuletzt) > CASE WHEN f.versuche < 5 THEN 1 ELSE 30 END)
             ORDER BY a.start_time DESC LIMIT ?1",
        )
        .and_then(|mut s| s.query_map([n as i64], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
        .map_err(e2s)?;
    let mut absagen = 0;
    for (id, tag) in &offen {
        // Die ID landet im Dateinamen.
        let antwort = if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            Datei::Keine
        } else {
            garmin.originaldatei(id).map_err(e2s)?
        };
        let datei = match antwort {
            Datei::Abgelehnt(status) => {
                conn.execute(
                    "INSERT INTO original_fehler (source, external_id, fehler, zuletzt) VALUES ('garmin', ?1, ?2, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
                     ON CONFLICT DO UPDATE SET fehler = excluded.fehler, zuletzt = excluded.zuletzt, versuche = versuche + 1",
                    params![id, format!("HTTP {status}")],
                )
                .map_err(e2s)?;
                absagen += 1;
                if absagen >= ABBRUCH_NACH {
                    return Err(format!("Garmin gibt die Dateien gerade nicht heraus (Fehler {status}). Sportpult versucht es später wieder"));
                }
                std::thread::sleep(pause);
                continue;
            }
            Datei::Da(d) => Some(d),
            Datei::Keine => None,
        };
        absagen = 0;
        let relativ = format!("{}/{}_{}.zip", &tag[..4], tag, id);
        if let Some(d) = &datei {
            let ziel = basis.join(&relativ);
            let schreiben = || {
                std::fs::create_dir_all(basis.join(&tag[..4]))?;
                let teil = ziel.with_extension("teil");
                std::fs::write(&teil, d)?;
                std::fs::rename(&teil, &ziel)
            };
            schreiben().map_err(|e| format!("Die Datei ließ sich nicht auf diesem PC speichern: {e}"))?;
        }
        conn.execute(
            "INSERT OR REPLACE INTO original_file (source, external_id, path, byte_size) VALUES ('garmin', ?1, ?2, ?3)",
            params![id, datei.as_ref().map(|_| &relativ), datei.as_ref().map(|d| d.len() as i64)],
        )
        .map_err(e2s)?;
        conn.execute("DELETE FROM original_fehler WHERE source = 'garmin' AND external_id = ?1", [id]).map_err(e2s)?;
        // Ruecksicht auf Garmins Ratenlimit
        std::thread::sleep(pause);
    }
    Ok(offen.len())
}

fn e2s(e: impl std::fmt::Display) -> String {
    e.to_string()
}
