//! Auswertung der gesicherten Originaldateien. Je Datei stehen nur Kennwerte
//! in der Datenbank; der ganze Verlauf wird beim Oeffnen einer Aktivitaet neu
//! gelesen.

use sportpult_core::rusqlite::{params, Connection, Error, OptionalExtension};
use sportpult_verlauf::rechnen::{self, Kennwerte};
use sportpult_verlauf::Verlauf;

/// Version der Rechnung. Nach einer Erhoehung wird jede Datei neu ausgewertet.
pub const FASSUNG: i64 = 1;
/// Strecken, fuer die schnellste Abschnitte gespeichert werden.
pub const STRECKEN: &[f64] = &[1000.0, 5000.0, 10000.0, 21097.5, 42195.0];
/// Orte, aus denen der Umriss einer Strecke besteht.
const UMRISS: usize = 24;

#[derive(Debug, Clone, PartialEq)]
pub struct Offen {
    pub source: String,
    pub external_id: String,
    pub path: String,
    pub laufen: bool,
}

/// Dateien ohne aktuelle Auswertung, neueste Aktivitaeten zuerst.
pub fn offene(conn: &Connection, limit: i64) -> Result<Vec<Offen>, Error> {
    conn.prepare(
        "SELECT o.source, o.external_id, o.path, a.sport_type = 'running'
         FROM original_file o
         JOIN activity_source_link l ON l.source = o.source AND l.external_id = o.external_id
         JOIN activity a ON a.id = l.activity_id
         LEFT JOIN datei_auswertung d ON d.source = o.source AND d.external_id = o.external_id
         WHERE o.path IS NOT NULL AND COALESCE(d.fassung, 0) < ?1
         ORDER BY a.start_time DESC LIMIT ?2",
    )?
    .query_map([FASSUNG, limit], |r| Ok(Offen { source: r.get(0)?, external_id: r.get(1)?, path: r.get(2)?, laufen: r.get(3)? }))?
    .collect()
}

#[derive(Debug, Clone, Default)]
pub struct Auswertung {
    pub bestzeiten: Vec<(f64, f64)>,
    pub puls: Vec<(u16, f64)>,
    pub umriss: Vec<(f64, f64)>,
    pub kennwerte: Kennwerte,
}

/// Reine Rechnung ohne Datenbank, damit sie niemanden aufhaelt.
pub fn auswerten(v: &Verlauf, laufen: bool) -> Auswertung {
    Auswertung {
        bestzeiten: if laufen { rechnen::bestzeiten(v, STRECKEN) } else { Vec::new() },
        puls: rechnen::pulsverteilung(&v.punkte),
        umriss: rechnen::umriss(v, UMRISS),
        kennwerte: rechnen::kennwerte(v, laufen),
    }
}

/// Speichert das Ergebnis. Auch ein Fehler wird vermerkt, sonst wuerde dieselbe
/// kaputte Datei bei jedem Start erneut gelesen.
pub fn speichern(conn: &Connection, o: &Offen, r: &Result<Auswertung, String>) -> Result<(), Error> {
    let leer = Auswertung::default();
    let (a, fehler) = match r {
        Ok(a) => (a, None),
        Err(e) => (&leer, Some(e)),
    };
    let json = |v: serde_json::Value| v.to_string();
    let k = &a.kennwerte;
    conn.execute(
        "INSERT OR REPLACE INTO datei_auswertung
           (source, external_id, fassung, bestzeiten, puls, umriss, distanz_m, bewegt_s, ebene_s_km, m_je_schlag, drift_pct, fehler)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            o.source,
            o.external_id,
            FASSUNG,
            json(serde_json::json!(a.bestzeiten)),
            json(serde_json::json!(a.puls)),
            json(serde_json::json!(a.umriss)),
            r.is_ok().then_some(k.distanz_m),
            r.is_ok().then_some(k.bewegt_s),
            k.ebene_s_km,
            k.m_je_schlag,
            k.drift_pct,
            fehler
        ],
    )?;
    Ok(())
}

/// Pfad der Originaldatei einer Aktivitaet, relativ zum Ordner der Originale.
pub fn pfad(conn: &Connection, activity_id: i64) -> Result<Option<String>, Error> {
    conn.query_row(
        "SELECT o.path FROM activity_source_link l JOIN original_file o ON o.source = l.source AND o.external_id = l.external_id
         WHERE l.activity_id = ?1 AND o.path IS NOT NULL ORDER BY l.neben, l.id LIMIT 1",
        [activity_id],
        |r| r.get(0),
    )
    .optional()
}
