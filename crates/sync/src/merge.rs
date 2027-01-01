//! Vereinigung der Quellen (M3, gehärtet nach Review P5).
//!
//! Fingerprint: Startzeit ±180 s + kanonische Sportart + Dauer (symmetrische
//! Toleranz). Master-Regel: urspruengliche Quelle gewinnt ueber source_priority.
//! Automatischer Master-Wechsel, wenn die primaere Quelle spaeter auftaucht.
//! Rudern (und alles mit Concept2) hat eigene Regeln, siehe `erg_zusammenfuehren`.
//! Selbst Eingetragenes geht erst danach auf, siehe `eigene_abgleichen`.
//! Mehrdeutige Matches landen in merge_review (UNIQUE, idempotent), nie blind gemergt.

use chrono::{DateTime, Utc};
use serde_json::json;
use sportpult_core::rusqlite::{Connection, OptionalExtension, params};

use crate::connector::SyncError;
use crate::engine::activity_json;

/// Toleranz fuer die Startzeit beim Fingerprint-Matching.
pub const START_TOLERANCE_SECS: i64 = 180;

pub struct MergeEngine<'a> {
    conn: &'a Connection,
}

#[derive(Debug, Default, Clone)]
pub struct MergeReport {
    pub groups: usize,
    pub merged: usize,
    pub master_changed: usize,
    pub reviews: usize,
    /// Aktivitaeten mit unlesbarer Startzeit (uebersprungen und gezaehlt).
    pub invalid: usize,
}

#[derive(Clone)]
struct ActRow {
    id: i64,
    start: DateTime<Utc>,
    sport: String,
    duration: f64,
    master: String,
    /// Bezeichnung der Quelle, ohne Versionsanhaengsel.
    genau: String,
    distanz: Option<f64>,
    /// Pausen eines Logbook-Eintrags (Sekunden, Meter); duration und distanz
    /// enthalten sie dort nicht, in der Kopie bei Garmin vielleicht schon.
    pause: (f64, f64),
}

impl ActRow {
    fn ende(&self) -> DateTime<Utc> {
        self.start + chrono::Duration::milliseconds(((self.duration + self.pause.0) * 1000.0) as i64)
    }

    /// Gemeinsame Zeit in Sekunden.
    fn ueberlappung(&self, b: &ActRow) -> f64 {
        let ms = (self.ende().min(b.ende()) - self.start.max(b.start)).num_milliseconds();
        (ms as f64 / 1000.0).max(0.0)
    }

    fn abstand(&self, b: &ActRow) -> i64 {
        (self.start - b.start).num_seconds().abs()
    }

    /// Ist `b` nach Dauer und Strecke eine Kopie dieses Logbook-Eintrags? Die
    /// Uhrzeit zaehlt hier nicht: die Dienste geben Start, Ende und Zeitzone
    /// unterschiedlich an.
    fn kopie(&self, b: &ActRow) -> bool {
        let (Some(m), Some(bm)) = (self.distanz, b.distanz) else { return false };
        let nah = |x: f64, y: f64, anteil: f64, min: f64| (x - y).abs() <= (x * anteil).max(min);
        (nah(self.duration, b.duration, 0.005, 5.0) || nah(self.duration + self.pause.0, b.duration, 0.005, 5.0))
            && (nah(m, bm, 0.005, 10.0) || nah(m + self.pause.1, bm, 0.005, 10.0))
    }

    /// Unspezifische Uhr-Profile, mit denen man auch am Ergometer aufzeichnet.
    fn unspezifisch(&self) -> bool {
        matches!(
            self.genau.as_str(),
            "indoor_cardio" | "cardio_training" | "cardio" | "hiit" | "fitness_equipment" | "other" | "uncategorized"
        )
    }
}

/// Quelle von Aktivitaeten, die der Nutzer selbst eingetragen hat.
pub const EIGEN: &str = "manual";

/// Wer eine Uhrzeit eintraegt, schaetzt sie oft nur.
const EIGEN_UHRZEIT_SECS: i64 = 3 * 3600;

/// Groesster Abstand, bei dem eine falsch gestellte Uhr noch vermutet wird.
const UHR_FALSCH_SECS: i64 = 14 * 3600;

fn parse_iso(s: &str) -> Option<DateTime<Utc>> {
    crate::sport::parse_time(s)
}

/// Symmetrische Dauer-Toleranz: 5 % der kleineren Dauer, mindestens 60 s.
fn duration_tolerance(a: f64, b: f64) -> f64 {
    (a.min(b) * 0.05).max(60.0)
}

fn partner_von(paare: &[(usize, usize)], i: usize) -> impl Iterator<Item = usize> + '_ {
    paare.iter().filter_map(move |&(a, b)| if a == i { Some(b) } else if b == i { Some(a) } else { None })
}

/// Partner mit der meisten gemeinsamen Zeit, bei Gleichstand der naechste Start.
fn bester(rows: &[ActRow], i: usize, partner: impl Iterator<Item = usize>) -> Option<usize> {
    partner.max_by(|&a, &b| {
        let zeit = |p: usize| rows[i].ueberlappung(&rows[p]);
        zeit(a).total_cmp(&zeit(b)).then(rows[i].abstand(&rows[b]).cmp(&rows[i].abstand(&rows[a])))
    })
}

impl<'a> MergeEngine<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    /// Ein Lauf ueber alle Aktivitaeten: gruppieren, Master bestimmen, Dubletten
    /// aufloesen, Reviews anlegen. Idempotent.
    pub fn run(&self) -> Result<MergeReport, SyncError> {
        let mut report = MergeReport::default();
        let mut stmt = self.conn.prepare(
            "SELECT id, start_time, sport_type, duration_s, source_master, source_sport, distance_m FROM activity
             WHERE source_master <> 'manual' ORDER BY start_time",
        )?;
        let raw_rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, f64>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, Option<f64>>(6)?,
            ))
        })?;
        let mut rows = Vec::new();
        for row in raw_rows {
            let (id, start_s, sport, duration, master, genau, distanz) = row?;
            match parse_iso(&start_s) {
                Some(start) => rows.push(ActRow {
                    id,
                    start,
                    sport: sport.to_lowercase(),
                    duration,
                    master,
                    genau: sportpult_core::sportart::normiert(genau.as_deref().unwrap_or("")),
                    distanz: distanz.filter(|d| *d > 0.0),
                    pause: (0.0, 0.0),
                }),
                None => report.invalid += 1,
            }
        }

        self.erg_zusammenfuehren(&mut rows, &mut report)?;

        // Union-Find ueber echte Kandidatenpaare. Nach Startzeit sortiert liegen
        // alle Partner im ±180s-Fenster direkt dahinter; so bleibt der Lauf auch
        // mit der gesamten Historie (mehrere tausend Einheiten) schnell.
        rows.sort_by_key(|r| (r.start, r.id));
        let n = rows.len();
        let mut parent: Vec<usize> = (0..n).collect();
        fn find(parent: &mut Vec<usize>, x: usize) -> usize {
            if parent[x] != x {
                parent[x] = find(parent, parent[x]);
            }
            parent[x]
        }
        for i in 0..n {
            for j in i + 1..n {
                let (a, b) = (&rows[i], &rows[j]);
                if (b.start - a.start).num_seconds() > START_TOLERANCE_SECS {
                    break;
                }
                if a.sport != b.sport
                    || (a.duration - b.duration).abs() > duration_tolerance(a.duration, b.duration)
                {
                    continue;
                }
                // nur Paare aus verschiedenen Quellen
                let si = self.sources_of(a.id)?;
                let sj = self.sources_of(b.id)?;
                if si == sj || si.is_empty() || sj.is_empty() {
                    continue;
                }
                let ri = find(&mut parent, i);
                let rj = find(&mut parent, j);
                if ri != rj {
                    parent[ri] = rj;
                }
            }
        }

        // Gruppen sammeln
        let mut groups: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
        for i in 0..n {
            groups.entry(find(&mut parent, i)).or_default().push(i);
        }

        for group in groups.into_values() {
            if group.len() < 2 {
                continue;
            }
            report.groups += 1;
            let rows_group: Vec<ActRow> = group.iter().map(|&i| rows[i].clone()).collect();
            self.merge_group(&rows_group, &mut report)?;
        }
        self.eigene_abgleichen(&mut report)?;
        Ok(report)
    }

    /// Eine Einheit auf dem Ergometer kommt oft mehrfach an: aus dem Logbook, als
    /// Kopie des Logbooks in Garmin und als eigene Aufzeichnung der Uhr.
    /// Kopien erkennt man an Dauer und Strecke, jeder Eintrag hat hoechstens eine.
    /// Bei der Uhr weichen auch die ab (frueher gestartet, Einrudern und Hauptteil
    /// in einem). Niemand macht zwei Einheiten gleichzeitig, also entscheidet dort
    /// die gemeinsame Zeit. Das Logbook gewinnt, seine Eintraege bleiben
    /// untereinander immer getrennt.
    /// Entfernt aufgegangene Zeilen aus `rows`.
    fn erg_zusammenfuehren(&self, rows: &mut Vec<ActRow>, report: &mut MergeReport) -> Result<(), SyncError> {
        let logbook: std::collections::HashSet<i64> = self
            .conn
            .prepare("SELECT activity_id FROM activity_source_link WHERE source = 'concept2'")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        rows.sort_by_key(|r| (r.start, r.id));
        for r in rows.iter_mut().filter(|r| logbook.contains(&r.id)) {
            r.pause = self.pausen(r.id)?;
        }
        let ist_c2 = |r: &ActRow| logbook.contains(&r.id);

        let mut paare: Vec<(usize, usize)> = Vec::new();
        for i in 0..rows.len() {
            for j in i + 1..rows.len() {
                let (a, b) = (&rows[i], &rows[j]);
                if (b.start - a.start).num_seconds() as f64 > a.duration.max(START_TOLERANCE_SECS as f64) {
                    break;
                }
                let c2 = ist_c2(a) || ist_c2(b);
                if (ist_c2(a) && ist_c2(b)) || !(c2 || (a.sport == "rowing" && b.sport == "rowing" && a.master == b.master)) {
                    continue;
                }
                let gemeinsam = a.ueberlappung(b);
                let (kurz, lang) = (a.duration.min(b.duration), a.duration.max(b.duration));
                let passt = if a.sport == b.sport && a.sport != "other" {
                    (kurz > 0.0 && gemeinsam >= 0.5 * kurz)
                        || (c2
                            && a.abstand(b) <= START_TOLERANCE_SECS
                            && lang - kurz <= duration_tolerance(a.duration, b.duration))
                } else {
                    let andere = if ist_c2(a) { b } else { a };
                    c2 && andere.unspezifisch() && lang > 0.0 && gemeinsam >= 0.8 * lang
                };
                if passt {
                    paare.push((i, j));
                }
            }
        }

        // Logbook-Eintraege, zu denen noch keine zweite Quelle gehoert.
        let mut allein = Vec::new();
        for (i, r) in rows.iter().enumerate() {
            if ist_c2(r) && self.sources_of(r.id)?.len() == 1 {
                allein.push(i);
            }
        }
        let mut kopien = Vec::new();
        for &i in &allein {
            for j in 0..rows.len() {
                let (c, b) = (&rows[i], &rows[j]);
                if !ist_c2(b)
                    && c.abstand(b) <= UHR_FALSCH_SECS
                    && (b.sport == c.sport || b.unspezifisch())
                    && c.kopie(b)
                    && !self.verworfen(c.id, b.id)?
                {
                    kopien.push((c.abstand(b), i, j));
                }
            }
        }
        kopien.sort();

        let mut weg = vec![false; rows.len()];
        let tx = self.conn.unchecked_transaction()?;
        for (_, i, j) in kopien {
            if !weg[j] && allein.contains(&i) {
                aufgehen(&tx, rows[i].id, rows[j].id)?;
                weg[j] = true;
                allein.retain(|&a| a != i);
            }
        }
        // Dann alles, was sich mit einem Logbook-Eintrag ueberschneidet, zuletzt
        // Garmin untereinander.
        for i in 0..rows.len() {
            if weg[i] || ist_c2(&rows[i]) {
                continue;
            }
            let partner = partner_von(&paare, i).filter(|&p| ist_c2(&rows[p]));
            if let Some(p) = bester(rows, i, partner) {
                aufgehen(&tx, rows[p].id, rows[i].id)?;
                weg[i] = true;
            }
        }
        // Eine Uhr-Aufzeichnung ueber mehrere Stuecke geht zuerst auf, sonst
        // die mit der kleineren Strecke.
        let betroffen: std::collections::BTreeSet<usize> = paare.iter().flat_map(|&(a, b)| [a, b]).collect();
        loop {
            let offen = |i: usize| partner_von(&paare, i).filter(|&p| !weg[p] && !ist_c2(&rows[p])).collect::<Vec<_>>();
            let naechste = betroffen
                .iter()
                .copied()
                .filter(|&i| !weg[i] && !ist_c2(&rows[i]))
                .map(|i| (i, offen(i)))
                .filter(|(_, p)| !p.is_empty())
                .max_by(|(a, pa), (b, pb)| {
                    let strecke = |i: usize| rows[i].distanz.unwrap_or(0.0);
                    pa.len().cmp(&pb.len()).then(strecke(*b).total_cmp(&strecke(*a))).then(a.cmp(b))
                });
            let Some((i, partner)) = naechste else { break };
            if let Some(p) = bester(rows, i, partner.into_iter()) {
                aufgehen(&tx, rows[p].id, rows[i].id)?;
            }
            weg[i] = true;
        }

        // Aehnlich, aber weder Kopie noch gleiche Zeit: das entscheidet der Nutzer.
        for i in allein {
            let c = &rows[i];
            // Inzwischen kann eine Aufzeichnung der Uhr darin aufgegangen sein.
            if c.sport != "rowing" || self.sources_of(c.id)?.len() > 1 {
                continue;
            }
            for (j, b) in rows.iter().enumerate() {
                let strecke_nah = match (c.distanz, b.distanz) {
                    (Some(x), Some(y)) => (x - y).abs() <= 0.05 * x,
                    _ => true,
                };
                if weg[j]
                    || ist_c2(b)
                    || b.sport != "rowing"
                    || c.abstand(b) > UHR_FALSCH_SECS
                    || (c.duration - b.duration).abs() > duration_tolerance(c.duration, b.duration)
                    || !strecke_nah
                {
                    continue;
                }
                report.reviews += tx.execute(
                    "INSERT OR IGNORE INTO merge_review (activity_id, candidate_source, candidate_external_id, reason)
                     SELECT ?1, source, external_id, 'gleiche Einheit mit anderer Uhrzeit?'
                     FROM activity_source_link WHERE activity_id = ?2 AND neben = 0 LIMIT 1",
                    params![c.id, b.id],
                )?;
            }
        }
        tx.commit()?;

        let anzahl = weg.iter().filter(|w| **w).count();
        report.merged += anzahl;
        report.groups += anzahl;
        let mut i = 0;
        rows.retain(|_| {
            i += 1;
            !weg[i - 1]
        });
        Ok(())
    }

    /// Pausenzeit (s) und Strecke in den Pausen (m) aus der Rohfassung des Logbooks.
    fn pausen(&self, activity_id: i64) -> Result<(f64, f64), SyncError> {
        let roh: Option<String> = self
            .conn
            .query_row(
                "SELECT p.payload FROM raw_payload p JOIN activity_source_link l
                   ON l.source = p.source AND l.external_id = p.external_id
                 WHERE l.activity_id = ?1 AND l.source = 'concept2' LIMIT 1",
                [activity_id],
                |r| r.get(0),
            )
            .optional()?;
        let v: serde_json::Value = roh.and_then(|p| serde_json::from_str(&p).ok()).unwrap_or_default();
        let zahl = |k: &str| v[k].as_f64().unwrap_or(0.0).max(0.0);
        Ok((zahl("rest_time") / 10.0, zahl("rest_distance")))
    }

    /// Hat der Nutzer gesagt, dass es zwei Einheiten sind?
    fn verworfen(&self, activity_id: i64, kandidat: i64) -> Result<bool, SyncError> {
        Ok(self.conn.prepare(
            "SELECT 1 FROM merge_review r JOIN activity_source_link l
               ON l.source = r.candidate_source AND l.external_id = r.candidate_external_id
             WHERE r.activity_id = ?1 AND l.activity_id = ?2 AND r.status = 'ignored'",
        )?.exists([activity_id, kandidat])?)
    }

    /// Selbst eingetragen und danach doch noch von Uhr oder Logbook gekommen: die
    /// gemessene Einheit bleibt und uebernimmt Empfinden, Notiz und Plan-Bezug.
    /// Eine genaue Startzeit fehlt meist, darum zaehlen Tag, Sportart und Dauer.
    /// Was beim Eintragen schon da war, bleibt getrennt: danach fragt die App dort.
    fn eigene_abgleichen(&self, report: &mut MergeReport) -> Result<(), SyncError> {
        struct Paar {
            abstand: f64,
            eigene: i64,
            geraet: i64,
            sicher: bool,
        }
        let mut stmt = self.conn.prepare(
            "SELECT m.id, m.start_time, m.duration_s, m.sport_type, m.distance_m, m.ohne_uhrzeit,
                    a.id, a.start_time, a.duration_s, a.zeit_s, a.sport_type, a.source_sport, a.distance_m
             FROM activity m JOIN einheit a
               ON a.source_master <> 'manual' AND a.created_at >= m.updated_at
              AND a.start_time > strftime('%Y-%m-%dT%H:%M:%SZ', m.start_time, '-1 day')
              AND a.start_time < strftime('%Y-%m-%dT%H:%M:%SZ', m.start_time, '+1 day')
             WHERE m.source_master = 'manual'",
        )?;
        let mut rows = stmt.query([])?;
        let mut paare = Vec::new();
        while let Some(r) = rows.next()? {
            let (Some(ms), Some(as_)) = (parse_iso(&r.get::<_, String>(1)?), parse_iso(&r.get::<_, String>(7)?)) else { continue };
            let tag = |t: DateTime<Utc>| t.with_timezone(&chrono::Local).date_naive();
            let (soll, sport): (f64, String) = (r.get(2)?, r.get(3)?);
            // Eingetragen wird mal mit, mal ohne Pausen: die passendere Zeit zaehlt.
            let (mit, ohne): (f64, f64) = (r.get(8)?, r.get(9)?);
            let ist = if (mit - soll).abs() < (ohne - soll).abs() { mit } else { ohne };
            let geraet = ActRow {
                id: r.get(6)?,
                start: as_,
                sport: r.get(10)?,
                duration: ist,
                master: String::new(),
                genau: sportpult_core::sportart::normiert(&r.get::<_, Option<String>>(11)?.unwrap_or_default()),
                distanz: r.get::<_, Option<f64>>(12)?.filter(|d| *d > 0.0),
                pause: (0.0, 0.0),
            };
            let eigene: i64 = r.get(0)?;
            let zu_fuss = |s: &str| matches!(s, "walking" | "hiking");
            let gleich = geraet.sport == sport;
            let verhaeltnis = soll.max(ist) / soll.min(ist).max(1.0);
            if tag(ms) != tag(as_)
                || !(gleich || geraet.unspezifisch() || (zu_fuss(&geraet.sport) && zu_fuss(&sport)))
                || verhaeltnis > 2.0
                || self.verworfen(geraet.id, eigene)?
            {
                continue;
            }
            let abstand = (soll - ist).abs();
            let zeit_ok = r.get::<_, bool>(5)? || (ms - as_).num_seconds().abs() <= EIGEN_UHRZEIT_SECS;
            let strecke_ok = match (r.get::<_, Option<f64>>(4)?.filter(|d| *d > 0.0), geraet.distanz) {
                (Some(x), Some(y)) => (x - y).abs() <= 0.3 * x.max(y),
                _ => true,
            };
            let sicher = gleich && zeit_ok && strecke_ok && abstand <= (0.25 * soll.max(ist)).max(600.0);
            paare.push(Paar { abstand, eigene, geraet: geraet.id, sicher });
        }
        drop(rows);
        paare.sort_by(|a, b| b.sicher.cmp(&a.sicher).then(a.abstand.total_cmp(&b.abstand)).then(a.geraet.cmp(&b.geraet)));
        let mut vergeben = std::collections::HashSet::new();
        for p in paare {
            if vergeben.contains(&(true, p.eigene)) || vergeben.contains(&(false, p.geraet)) {
                continue;
            }
            vergeben.insert((true, p.eigene));
            vergeben.insert((false, p.geraet));
            if p.sicher {
                let tx = self.conn.unchecked_transaction()?;
                aufgehen(&tx, p.geraet, p.eigene)?;
                tx.commit()?;
                report.groups += 1;
                report.merged += 1;
            } else {
                report.reviews += self.conn.execute(
                    "INSERT OR IGNORE INTO merge_review (activity_id, candidate_source, candidate_external_id, reason)
                     SELECT ?1, source, external_id, 'selbst eingetragen und aufgezeichnet?'
                     FROM activity_source_link WHERE activity_id = ?2 AND source = 'manual' LIMIT 1",
                    params![p.geraet, p.eigene],
                )?;
            }
        }
        Ok(())
    }

    fn sources_of(&self, activity_id: i64) -> Result<Vec<String>, SyncError> {
        let mut stmt = self
            .conn
            .prepare("SELECT DISTINCT source FROM activity_source_link WHERE activity_id = ?1")?;
        let mut sources: Vec<String> = stmt
            .query_map(params![activity_id], |r| r.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        sources.sort();
        Ok(sources)
    }

    fn merge_group(&self, group: &[ActRow], report: &mut MergeReport) -> Result<(), SyncError> {
        // Pro Activity: beste Quelle (niedrigster Rang) ueber ihre Links
        let mut ranked: Vec<(i64, i64, String)> = Vec::new(); // (rank, activity_id, source)
        for row in group {
            let (rank, source) = self.best_source(row.id, &row.sport)?;
            ranked.push((rank, row.id, source));
        }
        ranked.sort_by_key(|(rank, id, _)| (*rank, *id));

        let best_rank = ranked[0].0;
        let best: Vec<&(i64, i64, String)> = ranked.iter().filter(|(r, _, _)| *r == best_rank).collect();
        let (_, master_id, master_source) = (best[0].0, best[0].1, best[0].2.clone());

        if best.len() > 1 {
            // Mehrdeutig: ALLE gleichrangigen Kandidaten in die Review-Ansicht.
            for cand in &best[1..] {
                let ext_id = self
                    .conn
                    .query_row(
                        "SELECT external_id FROM activity_source_link WHERE activity_id = ?1 AND source = ?2 LIMIT 1",
                        params![cand.1, cand.2],
                        |r| r.get::<_, String>(0),
                    )
                    .optional()?
                    .unwrap_or_else(|| format!("activity:{}", cand.1));
                // 'ignored' respektieren: nicht wieder als pending anlegen
                let existing: Option<String> = self
                    .conn
                    .query_row(
                        "SELECT status FROM merge_review WHERE activity_id = ?1 AND candidate_source = ?2 AND candidate_external_id = ?3",
                        params![master_id, cand.2, ext_id],
                        |r| r.get(0),
                    )
                    .optional()?;
                match existing.as_deref() {
                    Some("ignored") => continue,
                    _ => {
                        self.conn.execute(
                            "INSERT OR IGNORE INTO merge_review (activity_id, candidate_source, candidate_external_id, reason)
                             VALUES (?1, ?2, ?3, 'ambiguous match: gleicher Rang')",
                            params![master_id, cand.2, ext_id],
                        )?;
                        report.reviews += 1;
                    }
                }
            }
            return Ok(());
        }

        let tx = self.conn.unchecked_transaction()?;
        for row in group {
            if row.id == master_id {
                continue;
            }
            aufgehen(&tx, master_id, row.id)?;
            report.merged += 1;
        }

        // Master-Quelle setzen, ggf. mit Historie (automatischer Master-Wechsel)
        let current_master: String = tx.query_row(
            "SELECT source_master FROM activity WHERE id = ?1",
            params![master_id],
            |r| r.get(0),
        )?;
        if current_master != master_source {
            let snapshot = activity_json(&tx, master_id)?;
            let version: i64 = tx.query_row(
                "SELECT COALESCE(MAX(version), 0) + 1 FROM activity_history WHERE activity_id = ?1",
                params![master_id],
                |r| r.get(0),
            )?;
            tx.execute(
                "INSERT INTO activity_history (activity_id, version, snapshot, source, reason)
                 VALUES (?1, ?2, ?3, ?4, 'master-switch')",
                params![master_id, version, snapshot.to_string(), master_source],
            )?;
            tx.execute(
                "UPDATE activity SET source_master = ?1, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ?2",
                params![master_source, master_id],
            )?;
            report.master_changed += 1;
        }
        tx.commit()?;
        Ok(())
    }

    /// Niedrigster Rang unter den Quellen einer Activity samt Quellname.
    fn best_source(&self, activity_id: i64, sport: &str) -> Result<(i64, String), SyncError> {
        let sources = self.sources_of(activity_id)?;
        let mut best: Option<(i64, String)> = None;
        for s in sources {
            let rank = source_rank(self.conn, sport, &s)?;
            if best.as_ref().map(|(r, _)| rank < *r).unwrap_or(true) {
                best = Some((rank, s));
            }
        }
        Ok(best.unwrap_or((100, "unknown".to_string())))
    }
}

/// Laesst `dublette` in `master_id` aufgehen: Links, Historie, Reviews, geplante
/// Einheiten und Samples werden umgehangen, erg_detail zusammengefuehrt. Puls und
/// Trainingseffekt fuellen Luecken, die uebrigen Werte bleiben die des Masters.
fn aufgehen(tx: &Connection, master_id: i64, dublette: i64) -> Result<(), SyncError> {
    tx.execute(
        "UPDATE activity SET
           avg_heart_rate = COALESCE(avg_heart_rate, (SELECT avg_heart_rate FROM activity WHERE id = ?2)),
           max_heart_rate = COALESCE(max_heart_rate, (SELECT max_heart_rate FROM activity WHERE id = ?2)),
           training_effect = COALESCE(training_effect, (SELECT training_effect FROM activity WHERE id = ?2))
         WHERE id = ?1",
        params![master_id, dublette],
    )?;
    tx.execute("UPDATE activity_source_link SET neben = 1 WHERE activity_id = ?1", [dublette])?;
    let snapshot = activity_json(tx, dublette)?;
    let quelle = snapshot["source_master"].as_str().unwrap_or("").to_string();
    let mut snap = snapshot;
    snap["merged_from_activity_id"] = json!(dublette);
    snap["merged_from_source"] = json!(quelle);
    let version: i64 = tx.query_row(
        "SELECT COALESCE(MAX(version), 0) + 1 FROM activity_history WHERE activity_id = ?1",
        params![master_id],
        |r| r.get(0),
    )?;
    tx.execute(
        "INSERT INTO activity_history (activity_id, version, snapshot, source, reason)
         VALUES (?1, ?2, ?3, ?4, 'merged')",
        params![master_id, version, snap.to_string(), quelle],
    )?;
    if quelle == EIGEN {
        // Das Geraet hat gemessen; Eingetragenes fuellt nur, was ihm fehlt. Der
        // Verweis entfaellt, denn eine echte zweite Quelle ist das nicht.
        tx.execute(
            "UPDATE activity SET
               distance_m = COALESCE(NULLIF(distance_m, 0), (SELECT distance_m FROM activity WHERE id = ?2)),
               elevation_gain_m = COALESCE(elevation_gain_m, (SELECT elevation_gain_m FROM activity WHERE id = ?2)),
               name = COALESCE(name, (SELECT name FROM activity WHERE id = ?2))
             WHERE id = ?1",
            params![master_id, dublette],
        )?;
        tx.execute("DELETE FROM activity_source_link WHERE activity_id = ?1 AND source = 'manual'", [dublette])?;
        tx.execute("DELETE FROM strength_set WHERE activity_id = ?2 AND EXISTS (SELECT 1 FROM strength_set WHERE activity_id = ?1)", [master_id, dublette])?;
    }
    // Hat der Nutzer zu beiden etwas eingetragen, bleibt nichts liegen.
    tx.execute(
        "UPDATE aktivitaet_eigen AS e SET
           gefuehl = COALESCE(e.gefuehl, d.gefuehl), anstrengung = COALESCE(e.anstrengung, d.anstrengung),
           notiz = NULLIF(TRIM(COALESCE(e.notiz, '') || char(10) || COALESCE(d.notiz, ''), char(10)), ''),
           wettkampf = MAX(e.wettkampf, d.wettkampf), wettkampf_eigen = COALESCE(MAX(e.wettkampf_eigen, d.wettkampf_eigen), e.wettkampf_eigen, d.wettkampf_eigen), offiziell_m = COALESCE(e.offiziell_m, d.offiziell_m),
           offiziell_s = COALESCE(e.offiziell_s, d.offiziell_s), goal_id = COALESCE(e.goal_id, d.goal_id),
           empfinden = COALESCE(e.empfinden, d.empfinden)
         FROM (SELECT gefuehl, anstrengung, notiz, wettkampf, wettkampf_eigen, offiziell_m, offiziell_s, goal_id, empfinden
                 FROM aktivitaet_eigen WHERE activity_id = ?2) d
         WHERE e.activity_id = ?1",
        params![master_id, dublette],
    )?;
    for table in [
        "activity_source_link",
        "activity_history",
        "merge_review",
        "planned_workouts",
        "activity_samples",
        "strength_set",
        "aktivitaet_eigen",
        "schwachstelle_eintrag",
        "plausibel",
    ] {
        tx.execute(
            &format!("UPDATE OR IGNORE {} SET activity_id = ?1 WHERE activity_id = ?2", table),
            params![master_id, dublette],
        )?;
    }
    // erg_detail zusammenfuehren statt umzubiegen (PK activity_id kollidiert sonst)
    let master_has_erg: Option<i64> = tx
        .query_row(
            "SELECT 1 FROM erg_detail WHERE activity_id = ?1",
            params![master_id],
            |r| r.get(0),
        )
        .optional()?;
    let dup_has_erg: Option<i64> = tx
        .query_row(
            "SELECT 1 FROM erg_detail WHERE activity_id = ?1",
            params![dublette],
            |r| r.get(0),
        )
        .optional()?;
    match (master_has_erg, dup_has_erg) {
        (Some(_), Some(_)) => {
            tx.execute(
                "UPDATE erg_detail SET
                   stroke_count = COALESCE(erg_detail.stroke_count, (SELECT stroke_count FROM erg_detail WHERE activity_id = ?2)),
                   stroke_rate_avg = COALESCE(erg_detail.stroke_rate_avg, (SELECT stroke_rate_avg FROM erg_detail WHERE activity_id = ?2)),
                   drag_factor = COALESCE(erg_detail.drag_factor, (SELECT drag_factor FROM erg_detail WHERE activity_id = ?2)),
                   split_500m_s = COALESCE(erg_detail.split_500m_s, (SELECT split_500m_s FROM erg_detail WHERE activity_id = ?2)),
                   avg_power_w = COALESCE(erg_detail.avg_power_w, (SELECT avg_power_w FROM erg_detail WHERE activity_id = ?2)),
                   energy_j = COALESCE(erg_detail.energy_j, (SELECT energy_j FROM erg_detail WHERE activity_id = ?2)),
                   calories_kcal = COALESCE(erg_detail.calories_kcal, (SELECT calories_kcal FROM erg_detail WHERE activity_id = ?2))
                 WHERE activity_id = ?1",
                params![master_id, dublette],
            )?;
            tx.execute("DELETE FROM erg_detail WHERE activity_id = ?1", params![dublette])?;
        }
        (None, Some(_)) => {
            tx.execute(
                "UPDATE erg_detail SET activity_id = ?1 WHERE activity_id = ?2",
                params![master_id, dublette],
            )?;
        }
        _ => {}
    }
    tx.execute("DELETE FROM activity WHERE id = ?1", params![dublette])?;
    Ok(())
}

/// Fuehrt das Paar eines offenen Eintrags zusammen, weil der Nutzer es so will.
/// Die bessere Quelle fuer die Sportart bleibt.
pub fn pruefung_zusammenlegen(conn: &Connection, id: i64) -> Result<bool, SyncError> {
    let paar: Option<(i64, i64)> = conn
        .query_row(
            "SELECT r.activity_id, l.activity_id FROM merge_review r
             JOIN activity_source_link l ON l.source = r.candidate_source AND l.external_id = r.candidate_external_id
             WHERE r.id = ?1 AND r.status = 'pending' AND l.activity_id <> r.activity_id",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((bleibt, geht)) = paar else { return Ok(false) };
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE merge_review SET status = 'merged', resolved_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ?1",
        [id],
    )?;
    aufgehen(&tx, bleibt, geht)?;
    tx.commit()?;
    Ok(true)
}

/// Rang einer Quelle in source_priority: exakter sport_type-Eintrag, sonst '*', sonst 100.
/// Wird von Engine (Upsert) und Merge gemeinsam genutzt.
pub fn source_rank(conn: &Connection, sport: &str, source: &str) -> Result<i64, SyncError> {
    if let Some(rank) = conn
        .query_row(
            "SELECT rank FROM source_priority WHERE sport_type = ?1 AND source = ?2",
            params![sport, source],
            |r| r.get::<_, i64>(0),
        )
        .optional()?
    {
        return Ok(rank);
    }
    if let Some(rank) = conn
        .query_row(
            "SELECT rank FROM source_priority WHERE sport_type = '*' AND source = ?1",
            params![source],
            |r| r.get::<_, i64>(0),
        )
        .optional()?
    {
        return Ok(rank);
    }
    Ok(100)
}
