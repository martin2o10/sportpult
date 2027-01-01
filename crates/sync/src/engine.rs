//! Sync-Engine: Lookback-Fenster, SHA-256-Aenderungserkennung, Upsert ueber
//! (source, external_id) mit Versionshistorie, gestufte Pruefung.
//!
//! Deterministisch: `now` wird als Parameter uebergeben, Tests brauchen keine Uhr.

use chrono::{DateTime, Duration, Utc};
use serde_json::json;
use sportpult_core::uebungen;
use sportpult_core::rusqlite::{Connection, OptionalExtension, params};

use crate::connector::{Connector, Detail, SyncError, Window};

/// Optionen fuer einen Sync-Lauf.
#[derive(Debug, Clone)]
pub struct SyncOptions {
    /// Lookback in Tagen (Default 30).
    pub lookback_days: i64,
    /// Tage nach Aufzeichnung, in denen Details immer geprueft werden (Default 14).
    pub detail_always_days: i64,
    /// Kraftsaetze stehen nicht in der Liste der Quelle. Bis zu diesem Alter
    /// werden sie deshalb immer verglichen, aeltere der Reihe nach.
    pub kraft_immer_tage: i64,
    /// So viele aeltere Krafteinheiten werden je Lauf hoechstens verglichen.
    pub kraft_nachpruefen: usize,
    /// Nur einzelne Aktivitaeten: der Stand der Quelle bleibt, wie er ist.
    pub einzeln: bool,
    /// Referenzzeitpunkt (deterministisch in Tests).
    pub now: DateTime<Utc>,
}

impl Default for SyncOptions {
    fn default() -> Self {
        Self {
            lookback_days: 30,
            detail_always_days: 14,
            kraft_immer_tage: 90,
            kraft_nachpruefen: 200,
            einzeln: false,
            now: Utc::now(),
        }
    }
}

/// Ergebnis eines Sync-Laufs.
#[derive(Debug, Clone, Default)]
pub struct SyncReport {
    pub source: String,
    pub window_from: String,
    pub window_to: String,
    pub listed: usize,
    pub new: usize,
    pub changed: usize,
    pub unchanged: usize,
    pub details_fetched: usize,
    pub upserted: usize,
    /// Ungelesene Zeitstempel (uebersprungen und gezaehlt).
    pub invalid: usize,
    /// Fehlgeschlagene Detailabrufe (external_ids).
    pub failed: Vec<String>,
    /// IDs neuer Aktivitaeten (nur is_new), fuer nachgelagerte Analyse (Issue #4).
    pub new_ids: Vec<i64>,
    /// IDs geaenderter Aktivitaeten, deren Analyse neu berechnet werden muss.
    pub changed_ids: Vec<i64>,
    /// Aktivitaeten, die die Quelle im Fenster nicht mehr liefert (neu bemerkt).
    pub missing: usize,
}

fn iso(t: DateTime<Utc>) -> String {
    t.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

pub fn parse_iso(s: &str) -> Option<DateTime<Utc>> {
    crate::sport::parse_time(s)
}

/// Eingabepruefung fuer manuelle Zeitraeume: from < to, to nicht in der Zukunft.
pub fn validate_range(from: DateTime<Utc>, to: DateTime<Utc>, now: DateTime<Utc>) -> Result<(), SyncError> {
    if from >= to {
        return Err(SyncError::InvalidData {
            src: "sync".to_string(),
            msg: "ungueltiger Zeitraum: from muss vor to liegen".to_string(),
        });
    }
    if to > now {
        return Err(SyncError::InvalidData {
            src: "sync".to_string(),
            msg: "ungueltiger Zeitraum: to liegt in der Zukunft".to_string(),
        });
    }
    Ok(())
}

pub struct SyncEngine<'a> {
    conn: &'a Connection,
}

impl<'a> SyncEngine<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    /// Automatischer Pull mit Lookback-Fenster (Default 30 Tage). Liegt der
    /// letzte erfolgreiche Sync weiter zurueck, wird ab dort gelesen, damit
    /// eine laengere Pause der App keine Luecke erzeugt (Review P10c).
    pub fn sync_source(
        &self,
        connector: &dyn Connector,
        opts: &SyncOptions,
    ) -> Result<SyncReport, SyncError> {
        let to = opts.now;
        let mut from = to - Duration::days(opts.lookback_days);
        let last: Option<String> = self
            .conn
            .query_row(
                "SELECT last_success_at FROM sync_state WHERE source = ?1",
                params![connector.source()],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(l) = last {
            if let Some(t) = parse_iso(&l) {
                if t < from {
                    from = t;
                }
            }
        }
        self.sync_window(connector, from, to, opts)
    }

    /// Manueller Neuabgleich eines Zeitraums (z. B. fuer aeltere Nachtraege).
    /// Validiert: from < to und to nicht in der Zukunft (Review P11a).
    pub fn resync_range(
        &self,
        connector: &dyn Connector,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        opts: &SyncOptions,
    ) -> Result<SyncReport, SyncError> {
        validate_range(from, to, opts.now)?;
        self.sync_window(connector, from, to, opts)
    }

    fn sync_window(
        &self,
        connector: &dyn Connector,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        opts: &SyncOptions,
    ) -> Result<SyncReport, SyncError> {
        let source = connector.source();
        let window = Window {
            from: iso(from),
            to: iso(to),
        };
        let refs = match connector.list(window.clone()) {
            Ok(refs) => refs,
            Err(e) => {
                if !opts.einzeln {
                    let _ = self.update_sync_state(source, &window, &SyncReport::default(), Some(&e), opts.now);
                }
                return Err(e);
            }
        };

        let mut report = SyncReport {
            source: source.to_string(),
            window_from: window.from.clone(),
            window_to: window.to.clone(),
            ..Default::default()
        };

        let mut kraft_rest = opts.kraft_nachpruefen;
        for r in &refs {
            report.listed += 1;
            let stored: Option<(String, String)> = self
                .conn
                .query_row(
                    "SELECT COALESCE(list_hash, hash), COALESCE(detail_hash, hash) FROM raw_payload WHERE source = ?1 AND external_id = ?2",
                    params![source, r.external_id],
                    |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
                )
                .optional()?;

            // Aktive Bearbeitungsphase: Details immer pruefen.
            let in_detail_window = match parse_iso(&r.start_time) {
                Some(t) => t >= opts.now - Duration::days(opts.detail_always_days),
                None => {
                    report.invalid += 1;
                    continue;
                }
            };

            let hash_changed = stored.as_ref().map(|(lh, _)| lh.as_str()) != Some(r.hash.as_str());
            // Eine Korrektur an einem Satz aendert den Listeneintrag nicht sicher.
            let nachpruefen = !hash_changed && !in_detail_window && self.kraft_faellig(source, r, opts)?;
            if !hash_changed && !in_detail_window && (!nachpruefen || kraft_rest == 0) {
                report.unchanged += 1;
                continue;
            }
            if nachpruefen {
                kraft_rest -= 1;
            }

            let detail = match connector.fetch_detail(&r.external_id) {
                Ok(d) => d,
                Err(e) => {
                    // Die Quelle mag gerade nicht, der Rest kommt beim naechsten Mal.
                    if nachpruefen {
                        kraft_rest = 0;
                        report.unchanged += 1;
                        continue;
                    }
                    report.failed.push(r.external_id.clone());
                    if !opts.einzeln {
                        let _ = self.update_sync_state(source, &window, &report, Some(&e), opts.now);
                    }
                    continue;
                }
            };
            report.details_fetched += 1;

            let is_new = stored.is_none();
            // Echte Aenderung am Detail-Payload (Stufe 2), nicht nur am Listen-Hash.
            let detail_changed =
                stored.as_ref().map(|(_, dh)| dh.as_str()) != Some(detail.hash.as_str());
            if !is_new && !detail_changed {
                // Im 14-Tage-Fenster wird das Detail geprueft, aber ohne Aenderung
                // weder Historizienzelle noch UPDATE geschrieben.
                self.geprueft(source, &r.external_id, opts)?;
                report.unchanged += 1;
                continue;
            }
            let id = self.upsert(source, &detail, &r.hash)?;
            self.geprueft(source, &r.external_id, opts)?;
            report.upserted += 1;
            if is_new {
                report.new += 1;
                report.new_ids.push(id);
            } else {
                report.changed += 1;
                report.changed_ids.push(id);
            }
        }

        if opts.einzeln {
            return Ok(report);
        }
        report.missing = self.mark_missing(source, &refs, from, to, opts.now)?;
        self.update_sync_state(source, &window, &report, None, opts.now)?;
        Ok(report)
    }

    /// Haelt fest, wann die Details zuletzt mit der Quelle verglichen wurden.
    fn geprueft(&self, source: &str, external_id: &str, opts: &SyncOptions) -> Result<(), SyncError> {
        self.conn.execute(
            "UPDATE activity_source_link SET geprueft_am = ?3 WHERE source = ?1 AND external_id = ?2",
            params![source, external_id, iso(opts.now)],
        )?;
        Ok(())
    }

    /// Krafteinheit, deren Saetze wieder mit der Quelle zu vergleichen sind: bis
    /// `kraft_immer_tage` immer, im ersten Jahr taeglich, danach monatlich.
    fn kraft_faellig(&self, source: &str, r: &crate::connector::ActivityRef, opts: &SyncOptions) -> Result<bool, SyncError> {
        let stand: Option<Option<String>> = self
            .conn
            .query_row(
                "SELECT l.geprueft_am FROM activity_source_link l JOIN activity a ON a.id = l.activity_id
                 WHERE l.source = ?1 AND l.external_id = ?2 AND a.sport_type = 'strength'",
                params![source, r.external_id],
                |z| z.get(0),
            )
            .optional()?;
        let (Some(stand), Some(start)) = (stand, parse_iso(&r.start_time)) else { return Ok(false) };
        let alter = opts.now - start;
        let pause = match alter.num_days() {
            t if t <= opts.kraft_immer_tage => return Ok(true),
            0..=365 => Duration::hours(20),
            _ => Duration::days(30),
        };
        Ok(stand.and_then(|s| parse_iso(&s)).map_or(true, |s| opts.now - s >= pause))
    }

    /// Vergleicht eine einzelne Aktivitaet sofort mit der Quelle.
    pub fn neu_laden(&self, connector: &dyn Connector, start: DateTime<Utc>, now: DateTime<Utc>) -> Result<SyncReport, SyncError> {
        let opts = SyncOptions { detail_always_days: 36_500, einzeln: true, now, ..Default::default() };
        self.sync_window(connector, start - Duration::minutes(30), start + Duration::minutes(30), &opts)
    }

    /// Vermerkt Aktivitaeten, die in der Quelle geloescht wurden. Geloescht wird
    /// hier nichts, die lokale Fassung ist auch die Sicherung des Nutzers.
    fn mark_missing(
        &self,
        source: &str,
        refs: &[crate::connector::ActivityRef],
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Result<usize, SyncError> {
        // Eine leere Liste ist eher eine Stoerung als eine geloeschte Historie.
        if refs.is_empty() {
            return Ok(0);
        }
        let da: std::collections::HashSet<&str> = refs.iter().map(|r| r.external_id.as_str()).collect();
        // Abstand zum Fensterrand: nach einer Vereinigung kann die gespeicherte
        // Startzeit von der dieser Quelle abweichen.
        let rand = Duration::hours(1);
        let bekannt: Vec<(String, bool)> = self
            .conn
            .prepare(
                "SELECT l.external_id, l.missing_since IS NOT NULL FROM activity_source_link l
                 JOIN activity a ON a.id = l.activity_id
                 WHERE l.source = ?1 AND a.start_time >= ?2 AND a.start_time < ?3",
            )?
            .query_map(params![source, iso(from + rand), iso(to - rand)], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let mut neu = 0;
        for (id, vermerkt) in bekannt {
            let fehlt = !da.contains(id.as_str());
            if fehlt != vermerkt {
                self.conn.execute(
                    "UPDATE activity_source_link SET missing_since = ?3 WHERE source = ?1 AND external_id = ?2",
                    params![source, id, fehlt.then(|| iso(now))],
                )?;
                neu += fehlt as usize;
            }
        }
        Ok(neu)
    }

    /// Upsert ueber (source, external_id). Alte Version landet vorher in activity_history,
    /// alte Rohfassung in raw_payload_history. `list_hash` ist der Stufe-1-Hash.
    fn upsert(&self, source: &str, detail: &Detail, list_hash: &str) -> Result<i64, SyncError> {
        let tx = self.conn.unchecked_transaction()?;
        let a = &detail.activity;
        let existing: Option<(i64, bool)> = tx
            .query_row(
                "SELECT activity_id, neben FROM activity_source_link WHERE source = ?1 AND external_id = ?2",
                params![source, detail.external_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;

        let activity_id = match existing {
            Some((id, neben)) => {
                // Master-Regel (P3): eine nachrangige Quelle darf die Felder der
                // Aktivitaet nicht ueberschreiben. Sie aktualisiert nur Link und Rohdaten.
                let (cur_master, cur_sport): (String, String) = tx.query_row(
                    "SELECT source_master, sport_type FROM activity WHERE id = ?1",
                    params![id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )?;
                let new_rank = crate::merge::source_rank(&tx, &cur_sport, source)?;
                let master_rank = crate::merge::source_rank(&tx, &cur_sport, &cur_master)?;
                if neben || new_rank > master_rank {
                    tx.execute(
                        "INSERT INTO activity_source_link (activity_id, source, external_id)
                         VALUES (?1, ?2, ?3)
                         ON CONFLICT(source, external_id) DO UPDATE SET
                           activity_id = excluded.activity_id,
                           last_synced_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
                        params![id, source, detail.external_id],
                    )?;
                    write_raw_payload(&tx, source, detail, list_hash)?;
                    tx.commit()?;
                    return Ok(id);
                }
                let snapshot = activity_json(&tx, id)?;
                let version: i64 = tx.query_row(
                    "SELECT COALESCE(MAX(version), 0) + 1 FROM activity_history WHERE activity_id = ?1",
                    params![id],
                    |row| row.get(0),
                )?;
                tx.execute(
                    "INSERT INTO activity_history (activity_id, version, snapshot, source, reason)
                     VALUES (?1, ?2, ?3, ?4, 'upsert')",
                    params![id, version, snapshot.to_string(), source],
                )?;
                tx.execute(
                    "UPDATE activity SET
                       start_time = ?1, duration_s = ?2, sport_type = ?3,
                       distance_m = ?4, calories_kcal = ?5, training_effect = COALESCE(?6, training_effect),
                       name = ?7, avg_heart_rate = COALESCE(?8, avg_heart_rate),
                       max_heart_rate = COALESCE(?9, max_heart_rate),
                       elevation_gain_m = ?10, source_sport = ?12,
                       updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                     WHERE id = ?11",
                    params![
                        a.start_time, a.duration_s, a.sport_type, a.distance_m,
                        a.calories_kcal, a.training_effect, a.name, a.avg_heart_rate,
                        a.max_heart_rate, a.elevation_gain_m, id, a.source_sport
                    ],
                )?;
                id
            }
            None => {
                tx.execute(
                    "INSERT INTO activity
                       (start_time, duration_s, sport_type, source_master, distance_m,
                        calories_kcal, training_effect, name, avg_heart_rate, max_heart_rate,
                        elevation_gain_m, source_sport)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                    params![
                        a.start_time, a.duration_s, a.sport_type, source, a.distance_m,
                        a.calories_kcal, a.training_effect, a.name, a.avg_heart_rate,
                        a.max_heart_rate, a.elevation_gain_m, a.source_sport
                    ],
                )?;
                tx.last_insert_rowid()
            }
        };

        tx.execute(
            "INSERT INTO activity_source_link (activity_id, source, external_id)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(source, external_id) DO UPDATE SET
               activity_id = excluded.activity_id,
               last_synced_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
            params![activity_id, source, detail.external_id],
        )?;

        write_raw_payload(&tx, source, detail, list_hash)?;

        if let Some(erg) = &detail.erg {
            tx.execute(
                "INSERT INTO erg_detail (activity_id, source, external_id, stroke_count,
                     stroke_rate_avg, drag_factor, split_500m_s, avg_power_w, energy_j, calories_kcal,
                     stroke_length_cm, peak_force_n, peak_force_position_pct)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                 ON CONFLICT(activity_id) DO UPDATE SET
                   stroke_count = excluded.stroke_count, stroke_rate_avg = excluded.stroke_rate_avg,
                   drag_factor = excluded.drag_factor, split_500m_s = excluded.split_500m_s,
                   avg_power_w = excluded.avg_power_w, energy_j = excluded.energy_j,
                   calories_kcal = excluded.calories_kcal,
                   stroke_length_cm = excluded.stroke_length_cm,
                   peak_force_n = excluded.peak_force_n,
                   peak_force_position_pct = excluded.peak_force_position_pct,
                   fetched_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
                params![
                    activity_id,
                    source,
                    detail.external_id,
                    erg.stroke_count,
                    erg.stroke_rate_avg,
                    erg.drag_factor,
                    erg.split_500m_s,
                    erg.avg_power_w,
                    erg.energy_j,
                    erg.calories_kcal,
                    erg.stroke_length_cm,
                    erg.peak_force_n,
                    erg.peak_force_position_pct
                ],
            )?;
        }

        // Messwert-Zeitreihe (activity_samples) idempotent neu schreiben:
        // nur die Felder dieser Quelle (Praefix "erg_") anfassen.
        tx.execute(
            "DELETE FROM activity_samples WHERE activity_id = ?1 AND field LIKE 'erg_%'",
            params![activity_id],
        )?;
        for s in &detail.samples {
            tx.execute(
                "INSERT INTO activity_samples (activity_id, seq, ts, field, value, unit)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![activity_id, s.seq, s.ts, s.field, s.value, s.unit],
            )?;
        }

        // Kraftsaetze der Quelle fuer diese Aktivitaet idempotent neu schreiben.
        tx.execute(
            "DELETE FROM strength_set WHERE activity_id = ?1 AND source = ?2",
            params![activity_id, source],
        )?;
        for s in &detail.strength_sets {
            let exercise_id = match &s.exercise_raw {
                Some(raw) => Some(resolve_exercise(&tx, source, raw)?),
                None => None,
            };
            tx.execute(
                "INSERT INTO strength_set (activity_id, exercise_id, set_number, reps, weight_kg, rpe, duration_s, performed_at, source)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    activity_id,
                    exercise_id,
                    s.set_number,
                    s.reps,
                    s.weight_kg,
                    s.rpe,
                    s.duration_s,
                    s.performed_at,
                    source
                ],
            )?;
        }
        tx.commit()?;
        Ok(activity_id)
    }

    fn update_sync_state(
        &self,
        source: &str,
        window: &Window,
        report: &SyncReport,
        error: Option<&SyncError>,
        now: DateTime<Utc>,
    ) -> Result<(), SyncError> {
        let now = iso(now);
        let stats = json!({
            "listed": report.listed,
            "new": report.new,
            "changed": report.changed,
            "unchanged": report.unchanged,
            "details_fetched": report.details_fetched,
            "upserted": report.upserted,
            "invalid": report.invalid,
            "failed": report.failed,
        });
        match error {
            Some(e) => self.conn.execute(
                "INSERT INTO sync_state (source, last_sync_at, last_error, last_error_at)
                 VALUES (?1, ?2, ?3, ?2)
                 ON CONFLICT(source) DO UPDATE SET
                   last_sync_at = ?2, last_error = ?3, last_error_at = ?2",
                params![source, now, e.to_string()],
            )?,
            None => self.conn.execute(
                "INSERT INTO sync_state (source, last_sync_at, last_success_at, window_start, window_end, stats)
                 VALUES (?1, ?2, ?2, ?3, ?4, ?5)
                 ON CONFLICT(source) DO UPDATE SET
                   last_sync_at = ?2, last_success_at = ?2,
                   window_start = ?3, window_end = ?4, last_error = NULL, stats = ?5",
                params![source, now, window.from, window.to, stats.to_string()],
            )?,
        };
        Ok(())
    }
}

/// Schreibt die aktuelle Rohfassung nach raw_payload; eine abweichende alte
/// Fassung wird vorher in raw_payload_history gesichert.
fn write_raw_payload(
    tx: &sportpult_core::rusqlite::Transaction,
    source: &str,
    detail: &Detail,
    list_hash: &str,
) -> Result<(), SyncError> {
    let old_raw: Option<(String, String, String, String, Option<i64>, String)> = tx
        .query_row(
            "SELECT COALESCE(list_hash, hash), COALESCE(detail_hash, hash), payload, format, byte_size, fetched_at
             FROM raw_payload WHERE source = ?1 AND external_id = ?2",
            params![source, detail.external_id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            },
        )
        .optional()?;
    if let Some((old_list_hash, old_detail_hash, old_payload, old_format, old_size, old_fetched)) =
        &old_raw
    {
        if old_detail_hash != &detail.hash {
            tx.execute(
                "INSERT INTO raw_payload_history
                   (source, external_id, list_hash, detail_hash, payload, format, byte_size, fetched_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    source,
                    detail.external_id,
                    old_list_hash,
                    old_detail_hash,
                    old_payload,
                    old_format,
                    old_size,
                    old_fetched
                ],
            )?;
        }
    }
    tx.execute(
        "INSERT INTO raw_payload (source, external_id, hash, list_hash, detail_hash, payload, format, byte_size)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'json', ?7)
         ON CONFLICT(source, external_id) DO UPDATE SET
           hash = excluded.hash, list_hash = excluded.list_hash, detail_hash = excluded.detail_hash,
           payload = excluded.payload, format = 'json', byte_size = excluded.byte_size,
           fetched_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
        params![
            source,
            detail.external_id,
            detail.hash,
            list_hash,
            detail.hash,
            detail.raw_payload,
            detail.raw_payload.len() as i64
        ],
    )?;
    Ok(())
}

/// Uebung ueber exercise_alias normalisieren: canonical_name ist der deutsche
/// Name in richtiger Schreibweise. Legt exercise und Alias bei Bedarf an.
pub(crate) fn resolve_exercise(
    tx: &Connection,
    source: &str,
    raw_name: &str,
) -> Result<i64, SyncError> {
    if let Some(id) = tx
        .query_row(
            "SELECT exercise_id FROM exercise_alias WHERE source = ?1 AND raw_name = ?2",
            params![source, raw_name],
            |r| r.get::<_, i64>(0),
        )
        .optional()?
    {
        return Ok(id);
    }
    let name = uebungen::name(raw_name, None);
    tx.execute(
        "INSERT OR IGNORE INTO exercise (canonical_name, muscle_groups) VALUES (?1, ?2)",
        params![name, json!(uebungen::muskeln(&name)).to_string()],
    )?;
    let id: i64 = tx.query_row("SELECT id FROM exercise WHERE canonical_name = ?1", params![name], |r| r.get(0))?;
    tx.execute(
        "INSERT OR IGNORE INTO exercise_alias (exercise_id, source, raw_name) VALUES (?1, ?2, ?3)",
        params![id, source, raw_name],
    )?;
    Ok(id)
}

/// Uebernimmt aus den Rohdaten von Garmin, was dort als Wettkampf gilt, auch fuer
/// laengst Geladenes. Was der Nutzer selbst gesagt hat, bleibt. Liefert die
/// geaenderten Aktivitaeten.
pub fn wettkaempfe_uebernehmen(conn: &Connection) -> Result<Vec<i64>, SyncError> {
    let tx = conn.unchecked_transaction()?;
    // Liste: eventType, einzelne Aktivitaet: eventTypeDTO.
    let rennen = "SELECT l.activity_id FROM activity_source_link l JOIN raw_payload r ON r.source = l.source AND r.external_id = l.external_id
                  WHERE l.source = 'garmin' AND r.payload LIKE '%\"race\"%' AND json_valid(r.payload)
                    AND 'race' IN (json_extract(r.payload, '$.eventType.typeKey'), json_extract(r.payload, '$.eventTypeDTO.typeKey'))";
    let mut ids = Vec::new();
    for sql in [
        format!(
            "INSERT INTO aktivitaet_eigen (activity_id, wettkampf) SELECT DISTINCT activity_id, 1 FROM ({rennen}) WHERE true
             ON CONFLICT(activity_id) DO UPDATE SET wettkampf = 1 WHERE wettkampf = 0 AND wettkampf_eigen IS NULL RETURNING activity_id"
        ),
        format!("UPDATE aktivitaet_eigen SET wettkampf = 0 WHERE wettkampf = 1 AND wettkampf_eigen IS NULL AND activity_id NOT IN ({rennen}) RETURNING activity_id"),
    ] {
        for id in tx.prepare(&sql)?.query_map([], |r| r.get(0))? {
            ids.push(id?);
        }
    }
    tx.commit()?;
    Ok(ids)
}

/// Bringt Uebungen aus frueheren Fassungen auf den deutschen Namen und legt
/// zusammen, was danach gleich heisst. Beliebig oft aufrufbar. Liefert, wie
/// viele Uebungen sich geaendert haben.
pub fn uebungen_angleichen(conn: &Connection) -> Result<usize, SyncError> {
    let tx = conn.unchecked_transaction()?;
    // Der Rohname der Quelle hat noch die Gross- und Kleinschreibung.
    let alle: Vec<(i64, String, String, Option<String>)> = tx
        .prepare(
            "SELECT e.id, e.canonical_name, e.muscle_groups,
                    (SELECT x.raw_name FROM exercise_alias x WHERE x.exercise_id = e.id ORDER BY x.id LIMIT 1)
             FROM exercise e ORDER BY e.id",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<_, _>>()?;
    let mut n = 0;
    for (id, alt, muskeln, roh) in alle {
        let neu = uebungen::name(roh.as_deref().unwrap_or(&alt), None);
        let gruppen = if muskeln == "[]" { json!(uebungen::muskeln(&neu)).to_string() } else { muskeln.clone() };
        if neu == alt && gruppen == muskeln {
            continue;
        }
        n += 1;
        let ziel: Option<i64> = tx
            .query_row("SELECT id FROM exercise WHERE canonical_name = ?1 AND id != ?2", params![neu, id], |r| r.get(0))
            .optional()?;
        if let Some(ziel) = ziel {
            tx.execute("UPDATE strength_set SET exercise_id = ?1 WHERE exercise_id = ?2", [ziel, id])?;
            tx.execute("UPDATE exercise_alias SET exercise_id = ?1 WHERE exercise_id = ?2", [ziel, id])?;
            tx.execute("DELETE FROM exercise WHERE id = ?1", [id])?;
        } else {
            tx.execute("UPDATE exercise SET canonical_name = ?2, muscle_groups = ?3 WHERE id = ?1", params![id, neu, gruppen])?;
        }
    }
    tx.commit()?;
    Ok(n)
}

/// Entfernt eine Aktivitaet samt Rohdaten. Nur erlaubt, wenn keine Quelle sie
/// mehr liefert, sonst kaeme sie beim naechsten Abgleich wieder. Liefert die
/// Pfade gesicherter Originaldateien, die der Aufrufer loescht.
pub fn entfernen(conn: &Connection, id: i64) -> Result<Vec<String>, SyncError> {
    let tx = conn.unchecked_transaction()?;
    let links: Vec<(String, String, bool)> = tx
        .prepare("SELECT source, external_id, missing_since IS NOT NULL FROM activity_source_link WHERE activity_id = ?1")?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    if links.is_empty() || links.iter().any(|l| !l.2) {
        return Err(SyncError::InvalidData {
            src: "sync".into(),
            msg: "Die Aktivitaet ist in der Quelle noch vorhanden".into(),
        });
    }
    let mut dateien = Vec::new();
    for (source, ext, _) in &links {
        let datei: Option<Option<String>> = tx
            .query_row("SELECT path FROM original_file WHERE source = ?1 AND external_id = ?2", [source, ext], |r| r.get(0))
            .optional()?;
        dateien.extend(datei.flatten());
        for tabelle in ["original_file", "datei_auswertung", "raw_payload", "raw_payload_history"] {
            tx.execute(&format!("DELETE FROM {tabelle} WHERE source = ?1 AND external_id = ?2"), [source, ext])?;
        }
    }
    tx.execute("DELETE FROM activity WHERE id = ?1", [id])?;
    tx.commit()?;
    Ok(dateien)
}

/// Komplette activity-Zeile als JSON (fuer activity_history). Oeffentlich fuer merge.
pub fn activity_json(conn: &Connection, id: i64) -> Result<serde_json::Value, SyncError> {
    let mut stmt = conn.prepare(
        "SELECT id, start_time, duration_s, sport_type, source_master, distance_m,
                calories_kcal, training_effect, name, avg_heart_rate, max_heart_rate,
                elevation_gain_m, created_at, updated_at, source_sport
         FROM activity WHERE id = ?1",
    )?;
    let row = stmt.query_row(params![id], |r| {
        Ok(json!({
            "id": r.get::<_, i64>(0)?,
            "start_time": r.get::<_, String>(1)?,
            "duration_s": r.get::<_, f64>(2)?,
            "sport_type": r.get::<_, String>(3)?,
            "source_master": r.get::<_, String>(4)?,
            "distance_m": r.get::<_, Option<f64>>(5)?,
            "calories_kcal": r.get::<_, Option<f64>>(6)?,
            "training_effect": r.get::<_, Option<f64>>(7)?,
            "name": r.get::<_, Option<String>>(8)?,
            "avg_heart_rate": r.get::<_, Option<i64>>(9)?,
            "max_heart_rate": r.get::<_, Option<i64>>(10)?,
            "elevation_gain_m": r.get::<_, Option<f64>>(11)?,
            "created_at": r.get::<_, String>(12)?,
            "updated_at": r.get::<_, String>(13)?,
            "source_sport": r.get::<_, Option<String>>(14)?,
        }))
    })?;
    Ok(row)
}
