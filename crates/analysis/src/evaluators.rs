//! Evaluatoren je Sportart. Jede Analyse sagt in ganzen Saetzen, was gut war
//! und was besser geht, einmal allgemein und einmal mit Blick auf die Ziele.
//! Jede Wertung nennt ihre Zahlenbasis und, wo es eine sportfachliche Regel
//! ist, die Quelle aus docs/sportwissen.md. Ohne Quelle werden Werte nur
//! gezeigt, nicht bewertet.
//!
//! Massstab ist der aktuelle Stand: verglichen wird mit den letzten zwoelf
//! Wochen, ein Bestwert zaehlt hoechstens ein Jahr. Aeltere Rekorde sind nie
//! Vergleichswert.

use chrono::{DateTime, Datelike, Duration, Utc};
use serde_json::{Value, json};
use sportpult_core::rusqlite::{Connection, Error, OptionalExtension, params};
use sportpult_core::sportart;

use crate::bestleistungen;
use crate::bewertung::{Bewertung, Bezug};
use crate::text::{dauer, de, km, kurz, mmss, und, vor, zeit};
use crate::ziele::{self, Saisonziel, Ziele};
use crate::zonen;

#[derive(Debug, Clone)]
pub struct Verdict {
    pub kind: String,
    pub verdict: String,
    pub basis: Value,
    pub suggestions: Option<String>,
}

/// Version der Texte und Regeln. Nach einer Erhoehung schreibt die App alle
/// gespeicherten Bewertungen neu.
pub const FASSUNG: i64 = 4;

/// Aktuelle Form: so weit zurueck reichen Vergleiche.
pub const FORM_TAGE: i64 = 84;
/// Aeltere Bestwerte sind kein Massstab mehr.
pub const BEST_TAGE: i64 = 365;

// Regel-Konstanten mit Quelle (docs/sportwissen.md)
/// Laufumfang: mehr als 30 % Steigerung in 2 Wochen ging mit mehr Verletzungen einher [Nielsen 2014].
pub const UMFANG_WARNSCHWELLE: f64 = 0.30;
/// Mindest-Umfang der Vergleichs-2-Wochen, damit eine Prozentangabe sinnvoll ist (eigene Festlegung, keine Sportregel).
pub const UMFANG_MIN_BASIS_KM: f64 = 5.0;
/// FIRST: 3 Laeufe + 2 Cross-Einheiten pro Woche [FIRST].
pub const FIRST_LAEUFE: f64 = 3.0;
pub const FIRST_CROSS: f64 = 2.0;
/// 70-90 % der Ausdauerzeit locker [Stöggl 2015]; obere Grenze fuer "hart" daher 30 %.
pub const HART_ANTEIL_MAX: f64 = 0.30;
/// Epley-Schaetzung nur bis 10 Wiederholungen [LeSuer 1997].
pub const E1RM_MAX_WDH: i64 = 10;
/// Wer eine Uebung meist mit mehr Wiederholungen macht, haette sonst keinen
/// Verlauf. Bis 20 ist die Schaetzung deutlich ungenauer, folgt der Maximalkraft
/// aber noch eng [Reynolds 2006]. Sie dient dann nur dem Vergleich mit sich selbst.
pub const GROB_MAX_WDH: i64 = 20;
/// Ab diesem Abstand zum besten Satz der letzten zwoelf Wochen gilt eine
/// Uebung als leichter bzw. auf dem aktuellen Stand (eigene Festlegung).
const LEICHTER: f64 = 0.90;
/// Unterschiede darunter sind Tagesform und Messfehler (eigene Festlegung).
const AUSDAUER_PLUS: f64 = 0.03;

/// Sportarten, die im FIRST-Rahmen als Cross-Training zaehlen.
const CROSS: [&str; 2] = ["rowing", "cycling"];

/// Pace in Sekunden pro km; None ohne Strecke.
pub fn pace_s_per_km(duration_s: f64, distance_m: Option<f64>) -> Option<f64> {
    match distance_m {
        Some(d) if d > 0.0 && duration_s > 0.0 => Some(duration_s / (d / 1000.0)),
        _ => None,
    }
}

/// Geschaetzte Maximalkraft nach Epley: Gewicht x (1 + Wdh/30), nur 1-10 Wdh. [LeSuer 1997].
pub fn e1rm_epley(weight_kg: f64, reps: i64) -> Option<f64> {
    if weight_kg > 0.0 && (1..=E1RM_MAX_WDH).contains(&reps) {
        Some(if reps == 1 { weight_kg } else { weight_kg * (1.0 + reps as f64 / 30.0) })
    } else {
        None
    }
}

pub(crate) fn ts(t: DateTime<Utc>) -> String {
    t.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

pub struct ActivityRow {
    pub id: i64,
    pub start_time: String,
    /// Zeit ohne Pausen.
    pub duration_s: f64,
    pub sport_type: String,
    pub source_sport: Option<String>,
    pub distance_m: Option<f64>,
    pub calories_kcal: Option<f64>,
    pub avg_heart_rate: Option<i64>,
    pub max_heart_rate: Option<i64>,
    pub elevation_gain_m: Option<f64>,
}

pub fn load_activity(conn: &Connection, id: i64) -> Result<Option<ActivityRow>, Error> {
    conn.query_row(
        "SELECT id, start_time, zeit_s, sport_type, source_sport, distance_m, calories_kcal, avg_heart_rate, max_heart_rate, elevation_gain_m
         FROM einheit WHERE id = ?1",
        params![id],
        |r| {
            Ok(ActivityRow {
                id: r.get(0)?,
                start_time: r.get(1)?,
                duration_s: r.get(2)?,
                sport_type: r.get(3)?,
                source_sport: r.get(4)?,
                distance_m: r.get(5)?,
                calories_kcal: r.get(6)?,
                avg_heart_rate: r.get(7)?,
                max_heart_rate: r.get(8)?,
                elevation_gain_m: r.get(9)?,
            })
        },
    )
    .optional()
}

/// Gemeinsamer Kontext einer Analyse.
struct Ctx<'a> {
    conn: &'a Connection,
    a: &'a ActivityRow,
    /// Start der Aktivitaet (Bezug fuer alle Zeitfenster, damit eine spaeter
    /// neu erzeugte Analyse dieselben Fenster nutzt).
    start: DateTime<Utc>,
    /// Obergrenze der Fenster: Start + 1 s, damit die Einheit selbst mitzaehlt.
    bis: String,
    ziele: Ziele,
}

impl<'a> Ctx<'a> {
    fn new(conn: &'a Connection, a: &'a ActivityRow, now: DateTime<Utc>) -> Self {
        let start = DateTime::parse_from_rfc3339(&a.start_time)
            .map(|t| t.with_timezone(&Utc))
            .unwrap_or(now);
        Self {
            conn,
            a,
            start,
            bis: ts(start + Duration::seconds(1)),
            ziele: ziele::load(conn, start),
        }
    }

    fn von(&self, tage: i64) -> String {
        ts(self.start - Duration::days(tage))
    }

    /// Zeile mit allen aktiven Zielen fuer diese Sportart.
    fn zielzeile(&self) -> Option<String> {
        let mut teile = Vec::new();
        if let Some(s) = &self.ziele.saison {
            let mut t = format!("{} am {}, ", s.title, s.target_date.format("%d.%m.%Y"));
            t += &match s.wochen_bis(self.start) {
                0 => "in weniger als einer Woche".to_string(),
                1 => "in einer Woche".to_string(),
                n => format!("in {n} Wochen"),
            };
            if let Some(p) = s.zielpace_s_per_km() {
                t += &format!(", Zieltempo {} pro km", mmss(p));
            }
            teile.push(t);
        }
        let richtungen: Vec<String> = self.ziele.richtungen_fuer(&self.a.sport_type).iter().map(|r| r.title.clone()).collect();
        if !richtungen.is_empty() {
            teile.push(format!("dauerhafte Richtung {}", und(&richtungen)));
        }
        (!teile.is_empty()).then(|| format!("Deine Ziele: {}.", teile.join("; ")))
    }

    fn ziele_json(&self) -> Value {
        json!({
            "saison": self.ziele.saison.as_ref().map(|s| json!({
                "id": s.id,
                "title": s.title,
                "target_date": s.target_date.to_string(),
                "weeks_left": s.wochen_bis(self.start),
                "target_pace_s_per_km": s.zielpace_s_per_km().map(|p| p.round()),
            })),
            "richtungen": self.ziele.richtungen_fuer(&self.a.sport_type).iter().map(|r| r.title.clone()).collect::<Vec<_>>(),
        })
    }

    /// Lauf-km in (von, bis]: Fenster schliessen nahtlos aneinander an, eine
    /// Einheit genau 14 Tage vorher zaehlt nur zum aelteren Fenster.
    fn lauf_km(&self, von: &str, bis: &str) -> Result<f64, Error> {
        let m: f64 = self.conn.query_row(
            "SELECT COALESCE(SUM(distance_m), 0) FROM activity WHERE sport_type = 'running' AND start_time > ?1 AND start_time <= ?2",
            params![von, bis],
            |r| r.get(0),
        )?;
        Ok(m / 1000.0)
    }

    /// Anzahl Wochen, ueber die der 4-Wochen-Schnitt gebildet wird: weniger,
    /// wenn die Datenbank noch keine 4 Wochen Daten hat (Erst-Sync).
    fn wochen_basis(&self) -> Result<f64, Error> {
        let first: Option<String> = self
            .conn
            .query_row("SELECT MIN(start_time) FROM activity", [], |r| r.get(0))
            .optional()?
            .flatten();
        let tage = first
            .and_then(|f| DateTime::parse_from_rfc3339(&f).ok())
            .map(|f| (self.start - f.with_timezone(&Utc)).num_days() + 1)
            .unwrap_or(1)
            .clamp(1, 28);
        Ok(((tage as f64) / 7.0).ceil().max(1.0))
    }

    fn anzahl(&self, sportarten: &[&str], tage: i64) -> Result<i64, Error> {
        let platzhalter = sportarten.iter().map(|s| format!("'{}'", s)).collect::<Vec<_>>().join(",");
        self.conn.query_row(
            &format!(
                "SELECT COUNT(*) FROM activity WHERE sport_type IN ({}) AND start_time > ?1 AND start_time < ?2",
                platzhalter
            ),
            params![self.von(tage), self.bis],
            |r| r.get(0),
        )
    }

    fn puls_satz(&self) -> String {
        self.a.avg_heart_rate.map(|p| format!(" Dein Puls lag im Schnitt bei {p}.")).unwrap_or_default()
    }
}

/// Waehlt den Evaluator nach Sportart und liefert die Bewertung.
pub fn evaluate(conn: &Connection, a: &ActivityRow, now: DateTime<Utc>) -> Result<Verdict, Error> {
    let ctx = Ctx::new(conn, a, now);
    let mut b = Bewertung::default();
    let (kind, kopf, mut basis) = match a.sport_type.as_str() {
        "running" => evaluate_run(&ctx, &mut b)?,
        "strength" => evaluate_strength(&ctx, &mut b)?,
        "rowing" => evaluate_erg(&ctx, &mut b)?,
        _ => evaluate_default(&ctx),
    };
    // Saisonziel: Wochenstruktur nach FIRST und eigener Zeitrahmen
    if let Some(s) = ctx.ziele.saison.clone() {
        if s.ist_sportart("running") || s.sport_type.is_none() {
            regel_first_struktur(&ctx, &s, &mut b, &mut basis)?;
        }
        regel_budget(&ctx, &s, &mut b, &mut basis)?;
    }
    let zielzeile = ctx.zielzeile();
    let verdict = b.render(&kopf, zielzeile.as_deref());
    if let Value::Object(m) = &mut basis {
        m.insert("kopf".into(), json!(kopf));
        m.insert("zielzeile".into(), json!(zielzeile));
        m.insert("bewertung".into(), serde_json::to_value(&b).unwrap_or(Value::Null));
        m.insert("ziele".into(), ctx.ziele_json());
    }
    Ok(Verdict {
        kind,
        verdict,
        suggestions: b.suggestions(),
        basis,
    })
}

type Teil = (String, String, Value);

fn evaluate_run(ctx: &Ctx, b: &mut Bewertung) -> Result<Teil, Error> {
    let a = ctx.a;
    let conn = ctx.conn;
    let (count, total_m, longest_m, hm_6w): (i64, f64, f64, f64) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(distance_m), 0), COALESCE(MAX(distance_m), 0), COALESCE(SUM(elevation_gain_m), 0) FROM activity
         WHERE sport_type = 'running' AND start_time >= ?1 AND start_time < ?2 AND distance_m IS NOT NULL",
        params![ctx.von(42), ctx.bis],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let strecke = a.distance_m.unwrap_or(0.0);
    let pace_s = pace_s_per_km(a.duration_s, a.distance_m);
    // Laengster Lauf nur, wenn er alle anderen der 6 Wochen uebertrifft (kein Gleichstand).
    let longest_other: f64 = conn.query_row(
        "SELECT COALESCE(MAX(distance_m), 0) FROM activity
         WHERE sport_type = 'running' AND id != ?3 AND start_time >= ?1 AND start_time < ?2",
        params![ctx.von(42), ctx.bis, a.id],
        |r| r.get(0),
    )?;

    let mut kopf = format!("Du bist {} in {} gelaufen", km(strecke), dauer(a.duration_s));
    if let Some(p) = pace_s {
        kopf += &format!(", im Schnitt {} pro km", mmss(p));
    }
    if let Some(h) = a.elevation_gain_m.filter(|h| *h >= 20.0) {
        kopf += &format!(", mit {} Höhenmetern", de(h, 0));
    }
    kopf += ".";
    kopf += &ctx.puls_satz();

    // Schnellste Abschnitte dieses Laufs gegen die letzten zwoelf Monate
    let mut neue_best = Vec::new();
    for (name, wert, vorher) in bestleistungen::vergleich_lauf(conn, a.id, &a.start_time, &ctx.von(BEST_TAGE))? {
        if let Some(v) = vorher.filter(|v| wert < *v) {
            neue_best.push(format!("{name} in {} (bisher {})", zeit(wert), zeit(v)));
        }
    }
    if !neue_best.is_empty() {
        b.gut(Bezug::Allgemein, "Allgemein", format!("Deine schnellste Zeit der letzten zwölf Monate: {}.", und(&neue_best)), None);
    }

    // Allgemein: laengster Lauf (reine Einordnung)
    if strecke > longest_other && count > 1 {
        b.gut(Bezug::Allgemein, "Allgemein", format!("Mit {} war das dein längster Lauf der letzten sechs Wochen.", km(strecke)), None);
    }

    // Tempo bei gleichem Puls gegen die letzten zwoelf Wochen
    let je_schlag = |von: &str, bis: &str, nur: Option<i64>| -> Result<Vec<f64>, Error> {
        conn.prepare(
            "SELECT d.m_je_schlag FROM activity a
             JOIN activity_source_link l ON l.activity_id = a.id
             JOIN datei_auswertung d ON d.source = l.source AND d.external_id = l.external_id
             WHERE a.sport_type = 'running' AND a.start_time >= ?1 AND a.start_time < ?2 AND (?3 IS NULL OR a.id = ?3)
               AND d.m_je_schlag IS NOT NULL AND a.duration_s >= 1200",
        )?
        .query_map(params![von, bis, nur], |r| r.get(0))?
        .collect()
    };
    let effizienz = je_schlag(&a.start_time, &ctx.bis, Some(a.id))?.first().copied();
    let frueher = je_schlag(&ctx.von(FORM_TAGE), &a.start_time, None)?;
    if let (Some(e), Some(v), Some(puls)) = (effizienz, median(&frueher).filter(|_| frueher.len() >= 5), a.avg_heart_rate) {
        // Tempo auf der Ebene beim Puls von heute
        let tempo = |je: f64| 1000.0 / (je * puls as f64 / 60.0);
        if e >= v * (1.0 + AUSDAUER_PLUS) {
            b.gut(
                Bezug::Allgemein,
                "Allgemein",
                format!(
                    "Bei gleichem Puls warst du schneller als sonst: Bei Puls {puls} entspricht das heute {} pro km auf ebener Strecke, in den letzten zwölf Wochen waren es im Mittel {}.",
                    mmss(tempo(e)),
                    mmss(tempo(v))
                ),
                None,
            );
        }
    }

    // Allgemein: Umfangssprung (letzte 14 Tage gegen die 14 Tage davor) [Nielsen 2014]
    let km_2w = ctx.lauf_km(&ctx.von(14), &ctx.von(0))?;
    let km_vor = ctx.lauf_km(&ctx.von(28), &ctx.von(14))?;
    let steigerung = if km_vor >= UMFANG_MIN_BASIS_KM { Some(km_2w / km_vor - 1.0) } else { None };
    if let Some(st) = steigerung {
        let vergleich = format!("In den letzten zwei Wochen bist du {} km gelaufen, {} % mehr als in den zwei Wochen davor ({} km).", de(km_2w, 1), de(st * 100.0, 0), de(km_vor, 1));
        if st > UMFANG_WARNSCHWELLE {
            b.besser(
                Bezug::Allgemein,
                "Allgemein",
                format!("{vergleich} In Studien gab es mehr Laufverletzungen, wenn der Umfang in zwei Wochen um mehr als 30 % stieg. Steigere in den nächsten Tagen nicht weiter."),
                Some("Nielsen 2014"),
            );
        } else if st >= 0.05 {
            b.gut(
                Bezug::Allgemein,
                "Allgemein",
                format!("{vergleich} Das ist eine Steigerung mit Augenmaß."),
                Some("Nielsen 2014"),
            );
        }
    }

    let mut basis = json!({
        "distance_km": de(strecke / 1000.0, 1),
        "duration_s": a.duration_s,
        "pace_min_per_km": pace_s.map(mmss).unwrap_or_else(|| "-".to_string()),
        "pace_s_per_km": pace_s.map(|p| p.round()),
        "elevation_m": a.elevation_gain_m,
        "avg_hr": a.avg_heart_rate,
        "runs_last_6_weeks": count,
        "total_km_last_6_weeks": de(total_m / 1000.0, 1),
        "longest_km_last_6_weeks": de(longest_m / 1000.0, 1),
        "elevation_m_last_6_weeks": hm_6w,
        "km_last_2_weeks": de(km_2w, 1),
        "km_2_weeks_before": de(km_vor, 1),
        "volume_change_pct": steigerung.map(|s| (s * 100.0).round()),
    });

    // Saisonziel mit Zielzeit: Anteil Laufzeit schneller als Zielpace (4 Wochen).
    // Schneller als Wettkampf-Pace ist sicher nicht locker; ist dieser Anteil
    // groesser als 30 %, liegt die Verteilung ausserhalb von 70-90 % locker [Stöggl 2015].
    if let Some(s) = ctx.ziele.saison.as_ref().filter(|s| s.ist_sportart("running")) {
        if let Some(zp) = s.zielpace_s_per_km() {
            if let Some(p) = pace_s {
                // Reine Rechnung: ohne Planbezug ist nicht bekannt, ob die
                // Einheit locker oder schnell sein sollte.
                let diff = p - zp;
                b.hinweis(if diff.abs() < 1.0 {
                    format!("Dein Tempo entsprach genau dem Zieltempo von {} pro km.", mmss(zp))
                } else {
                    format!(
                        "Dein Tempo lag {} Sekunden pro km {} dem Zieltempo von {}.",
                        de(diff.abs(), 0),
                        if diff > 0.0 { "über" } else { "unter" },
                        mmss(zp)
                    )
                });
            }
            let (zeit_ges, zeit_hart): (f64, f64) = conn.query_row(
                "SELECT COALESCE(SUM(zeit_s), 0),
                        COALESCE(SUM(CASE WHEN zeit_s / (distance_m / 1000.0) < ?3 THEN zeit_s ELSE 0 END), 0)
                 FROM einheit WHERE sport_type = 'running' AND distance_m > 0 AND start_time > ?1 AND start_time < ?2",
                params![ctx.von(28), ctx.bis, zp],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let laeufe_4w = ctx.anzahl(&["running"], 28)?;
            if zeit_ges > 0.0 && laeufe_4w >= 3 {
                let anteil = zeit_hart / zeit_ges;
                if anteil > HART_ANTEIL_MAX {
                    b.besser(
                        Bezug::Saisonziel,
                        &s.title,
                        format!(
                            "In den letzten vier Wochen war {} % deiner Laufzeit schneller als dein Zieltempo von {} pro km. Ausdauersportler trainieren üblicherweise 70 bis 90 % der Zeit locker. Lauf also mehr Einheiten so ruhig, dass du dich dabei unterhalten kannst.",
                            de(anteil * 100.0, 0),
                            mmss(zp)
                        ),
                        Some("Stöggl 2015"),
                    );
                } else if let Some(locker) = zonen::anteil_locker(conn, ctx.start, &["running"], 28)?.filter(|l| *l >= 1.0 - HART_ANTEIL_MAX) {
                    // Langsamer als das Zieltempo heisst noch nicht ruhig. Das
                    // Lob gibt es nur, wenn auch der Puls dazu passt.
                    b.gut(
                        Bezug::Saisonziel,
                        &s.title,
                        format!(
                            "Du hältst dein Lauftraining überwiegend ruhig: In den letzten vier Wochen waren {} % davon im lockeren Pulsbereich.",
                            de(locker * 100.0, 0)
                        ),
                        Some("Stöggl 2015"),
                    );
                }
                if let Value::Object(m) = &mut basis {
                    m.insert("share_faster_than_target_pace_4w".into(), json!((anteil * 100.0).round()));
                }
            }
        }
    }

    // Dauerhafte Richtung (z. B. Trailrunning): Hoehenmeter als Beobachtung.
    for r in ctx.ziele.richtungen_fuer("running") {
        if hm_6w > 0.0 {
            b.hinweis(format!(
                "Für {} zählen auch die Höhenmeter: heute {}, in den letzten sechs Wochen zusammen {}.",
                r.title,
                de(a.elevation_gain_m.unwrap_or(0.0), 0),
                de(hm_6w, 0)
            ));
        }
    }

    Ok(("run".to_string(), kopf, basis))
}

pub(crate) fn median(w: &[f64]) -> Option<f64> {
    let mut w: Vec<f64> = w.iter().copied().filter(|x| x.is_finite()).collect();
    w.sort_by(f64::total_cmp);
    let n = w.len();
    (n > 0).then(|| if n % 2 == 1 { w[n / 2] } else { (w[n / 2 - 1] + w[n / 2]) / 2.0 })
}

/// Bester Satz: (geschaetzte Maximalkraft, Gewicht, Wiederholungen).
pub(crate) type Bestsatz = (f64, f64, i64);

/// Bis zu wie vielen Wiederholungen Saetze einer Uebung in den Vergleich kommen:
/// 20, wenn mindestens die Haelfte der Saetze mit Gewicht ueber zehn liegt.
pub(crate) fn wdh_grenze(saetze: impl Iterator<Item = (Option<f64>, Option<i64>)>) -> i64 {
    let (mut viele, mut alle) = (0, 0);
    for (_, wdh) in saetze.filter(|s| s.0.unwrap_or(0.0) > 0.0 && s.1.unwrap_or(0) > 0) {
        alle += 1;
        viele += (wdh > Some(E1RM_MAX_WDH)) as usize;
    }
    if viele * 2 >= alle && viele > 0 { GROB_MAX_WDH } else { E1RM_MAX_WDH }
}

pub(crate) fn bester_satz<'x>(saetze: impl Iterator<Item = (Option<f64>, Option<i64>)> + 'x, grenze: i64) -> Option<Bestsatz> {
    saetze
        .filter_map(|(kg, wdh)| {
            let (kg, wdh) = (kg?, wdh?);
            let grob = (kg > 0.0 && wdh > E1RM_MAX_WDH && wdh <= grenze).then(|| kg * (1.0 + wdh as f64 / 30.0));
            Some((e1rm_epley(kg, wdh).or(grob)?, kg, wdh))
        })
        .fold(None, |best: Option<Bestsatz>, x| if best.map_or(true, |b| x.0 > b.0) { Some(x) } else { best })
}

pub(crate) fn satz_text(s: &Bestsatz) -> String {
    format!("{} kg × {}", kurz(s.1), s.2)
}

fn evaluate_strength(ctx: &Ctx, b: &mut Bewertung) -> Result<Teil, Error> {
    let a = ctx.a;
    let conn = ctx.conn;
    type Satz = (Option<i64>, Option<String>, Option<i64>, Option<f64>);
    // Fragliche Saetze zaehlen erst, wenn der Nutzer sie bestaetigt hat.
    let mut stmt = conn.prepare(
        "SELECT s.exercise_id, e.canonical_name, s.reps, CASE WHEN s.fraglich THEN NULL ELSE s.weight_kg END
         FROM strength_set s LEFT JOIN exercise e ON e.id = s.exercise_id
         WHERE s.activity_id = ?1 ORDER BY s.set_number, s.id",
    )?;
    let saetze: Vec<Satz> = stmt
        .query_map(params![a.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<_, _>>()?;
    let total_volume: f64 = saetze.iter().map(|s| s.2.unwrap_or(0) as f64 * s.3.unwrap_or(0.0)).sum();

    // Uebungen in Reihenfolge des ersten Auftretens
    let mut uebungen: Vec<(i64, String)> = Vec::new();
    for s in &saetze {
        if let (Some(id), Some(name)) = (s.0, &s.1) {
            if !uebungen.iter().any(|u| u.0 == id) {
                uebungen.push((id, name.clone()));
            }
        }
    }

    // Fruehere Saetze einer Uebung mit Alter in Tagen, hoechstens ein Jahr
    let mut alt_stmt = conn.prepare(
        "SELECT s.reps, s.weight_kg, julianday(?3) - julianday(ac.start_time) FROM strength_set s JOIN activity ac ON ac.id = s.activity_id
         WHERE s.exercise_id = ?1 AND s.fraglich = 0 AND s.activity_id != ?2 AND ac.start_time < ?3 AND ac.start_time >= ?4",
    )?;
    let (mut auf_stand, mut neu, mut ex_json) = (Vec::new(), Vec::new(), Vec::new());
    for (id, name) in &uebungen {
        let eigene: Vec<&Satz> = saetze.iter().filter(|s| s.0 == Some(*id)).collect();
        let alt: Vec<(Option<i64>, Option<f64>, f64)> = alt_stmt
            .query_map(params![id, a.id, a.start_time, ctx.von(BEST_TAGE)], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<_, _>>()?;
        let grenze = wdh_grenze(eigene.iter().map(|s| (s.3, s.2)).chain(alt.iter().map(|s| (s.1, s.0))));
        let heute = bester_satz(eigene.iter().map(|s| (s.3, s.2)), grenze);
        let jahr = bester_satz(alt.iter().map(|s| (s.1, s.0)), grenze);
        let form = bester_satz(alt.iter().filter(|s| s.2 <= FORM_TAGE as f64).map(|s| (s.1, s.0)), grenze);
        match (heute, form, jahr) {
            (Some(h), _, Some(j)) if h.0 > j.0 + 0.05 => b.gut(
                Bezug::Allgemein,
                "Allgemein",
                format!("{name}: {} war dein stärkster Satz seit mindestens zwölf Monaten. Bisher waren es {}.", satz_text(&h), satz_text(&j)),
                Some("LeSuer 1997"),
            ),
            (Some(h), Some(f), _) if h.0 < f.0 * LEICHTER => b.hinweis(format!(
                "{name}: Diesmal warst du leichter unterwegs als zuletzt, dein stärkster Satz war {} nach {} in den letzten zwölf Wochen. Als leichter Tag ist das völlig in Ordnung.",
                satz_text(&h),
                satz_text(&f)
            )),
            (Some(_), Some(_), _) => auf_stand.push(name.clone()),
            (Some(h), None, Some(_)) => {
                let tage = alt.iter().map(|s| s.2).fold(f64::MAX, f64::min) as i64;
                b.hinweis(format!("{name}: Wieder dabei, das letzte Mal war {}. Dein neuer Ausgangswert ist {}.", vor(tage), satz_text(&h)));
            }
            _ => {}
        }
        // Ohne Zusatzgewicht zaehlen die Wiederholungen
        let max_wdh = |s: &mut dyn Iterator<Item = (Option<i64>, Option<f64>)>| s.filter(|s| s.1.unwrap_or(0.0) <= 0.0).filter_map(|s| s.0).max();
        let wdh = max_wdh(&mut eigene.iter().map(|s| (s.2, s.3)));
        let wdh_alt = max_wdh(&mut alt.iter().map(|s| (s.0, s.1)));
        if let (Some(w), Some(v), None) = (wdh, wdh_alt, heute) {
            if w > v {
                b.gut(
                    Bezug::Allgemein,
                    "Allgemein",
                    format!("{name}: {w} Wiederholungen am Stück ohne Zusatzgewicht hast du in den letzten zwölf Monaten nicht geschafft, bisher waren es {v}."),
                    None,
                );
            }
        }
        if alt.is_empty() {
            neu.push(name.clone());
        }
        ex_json.push(json!({
            "name": name,
            "sets": eigene.len(),
            "volume_kg": de(eigene.iter().map(|s| s.2.unwrap_or(0) as f64 * s.3.unwrap_or(0.0)).sum::<f64>(), 1),
            "top_weight_kg": eigene.iter().filter_map(|s| s.3).fold(None, |acc: Option<f64>, x| Some(acc.map_or(x, |m| m.max(x)))),
            "e1rm_kg": heute.map(|v| (v.0 * 10.0).round() / 10.0),
            "e1rm_best_12_weeks_kg": form.map(|v| (v.0 * 10.0).round() / 10.0),
            "e1rm_best_12_months_kg": jahr.map(|v| (v.0 * 10.0).round() / 10.0),
        }));
    }
    if !auf_stand.is_empty() {
        b.gut(Bezug::Allgemein, "Allgemein", format!("Auf dem Niveau der letzten zwölf Wochen: {}.", und(&auf_stand)), None);
    }
    if !neu.is_empty() && neu.len() < uebungen.len() {
        b.hinweis(format!("Neu oder seit über einem Jahr nicht gemacht: {}. Ab jetzt hast du dafür einen Vergleichswert.", und(&neu)));
    }

    // Saetze je Muskelgruppe in den letzten 7 Tagen (aus exercise.muscle_groups).
    // Nur gezaehlt, nicht bewertet: eine belegte Zielmenge haengt vom Plan ab.
    let gruppen = saetze_je_gruppe(conn, &ctx.von(7), &ctx.bis)?;
    if !gruppen.is_empty() {
        b.hinweis(format!(
            "Sätze je Muskelgruppe in den letzten sieben Tagen: {}.",
            gruppen.iter().map(|g| format!("{} {}", g.0, g.1)).collect::<Vec<_>>().join(", ")
        ));
    }

    let last_strength: Option<String> = conn
        .query_row(
            "SELECT MAX(start_time) FROM activity WHERE sport_type = 'strength' AND id != ?1 AND start_time < ?2",
            params![a.id, a.start_time],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    let days_since = last_strength
        .and_then(|s| DateTime::parse_from_rfc3339(&s).ok())
        .map(|t| (ctx.start - t.with_timezone(&Utc)).num_days())
        .unwrap_or(-1);

    let mut kopf = format!("Du hast {} Kraft trainiert", dauer(a.duration_s));
    if !saetze.is_empty() {
        let n = uebungen.len();
        kopf += &match n {
            0 => format!(", {} Sätze", saetze.len()),
            1 => format!(", {} Sätze einer Übung", saetze.len()),
            _ => format!(", {} Sätze aus {n} Übungen", saetze.len()),
        };
    }
    kopf += ".";
    if total_volume > 0.0 {
        kopf += &format!(" Zusammen hast du {} kg bewegt.", de(total_volume, 0));
    }

    // Saisonziel Ausdauer: Kraft parallel hilft [Berryman 2018]
    if let Some(s) = ctx.ziele.saison.as_ref().filter(|s| s.sport_type.as_deref() != Some("strength")) {
        let n = ctx.anzahl(&["strength"], 28)?;
        b.gut(
            Bezug::Saisonziel,
            &s.title,
            format!(
                "Krafttraining neben dem Ausdauertraining verbessert auch die Ausdauerleistung etwas, schweres Training am meisten. In den letzten vier Wochen waren es {}.",
                if n == 1 { "eine Einheit".to_string() } else { format!("{n} Einheiten") }
            ),
            Some("Berryman 2018"),
        );
    }

    let basis = json!({
        "exercises": ex_json,
        "sets": saetze.len(),
        "total_volume_kg": de(total_volume, 1),
        "days_since_last_strength": days_since,
        "duration_s": a.duration_s,
        "sets_per_muscle_group_7d": gruppen.iter().map(|g| json!({"group": g.0, "sets": g.1})).collect::<Vec<_>>(),
    });
    Ok(("strength".to_string(), kopf, basis))
}

/// Saetze je Muskelgruppe zwischen zwei Zeitpunkten, haeufigste zuerst.
pub(crate) fn saetze_je_gruppe(conn: &Connection, von: &str, bis: &str) -> Result<Vec<(String, i64)>, Error> {
    let mut st = conn.prepare(
        "SELECT e.muscle_groups FROM strength_set s JOIN activity ac ON ac.id = s.activity_id
         JOIN exercise e ON e.id = s.exercise_id
         WHERE ac.start_time >= ?1 AND ac.start_time < ?2 AND COALESCE(s.reps, 0) > 0",
    )?;
    let roh: Vec<String> = st.query_map(params![von, bis], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let mut gruppen: Vec<(String, i64)> = Vec::new();
    for g in roh {
        for m in serde_json::from_str::<Vec<String>>(&g).unwrap_or_default() {
            match gruppen.iter_mut().find(|x| x.0 == m) {
                Some(x) => x.1 += 1,
                None => gruppen.push((m, 1)),
            }
        }
    }
    gruppen.sort_by(|x, y| y.1.cmp(&x.1).then(x.0.cmp(&y.0)));
    Ok(gruppen)
}

fn evaluate_erg(ctx: &Ctx, b: &mut Bewertung) -> Result<Teil, Error> {
    let a = ctx.a;
    let conn = ctx.conn;
    #[derive(Default)]
    struct Erg {
        split: Option<f64>,
        watt: Option<f64>,
        drag: Option<f64>,
        zuege: Option<i64>,
        spm: Option<f64>,
        laenge: Option<f64>,
        kraft: Option<f64>,
        peak_pos: Option<f64>,
    }
    let erg = conn
        .query_row(
            "SELECT split_500m_s, avg_power_w, drag_factor, stroke_count, stroke_rate_avg,
                    stroke_length_cm, peak_force_n, peak_force_position_pct
             FROM erg_detail WHERE activity_id = ?1",
            params![a.id],
            |r| {
                Ok(Erg {
                    split: r.get(0)?,
                    watt: r.get(1)?,
                    drag: r.get(2)?,
                    zuege: r.get(3)?,
                    spm: r.get(4)?,
                    laenge: r.get(5)?,
                    kraft: r.get(6)?,
                    peak_pos: r.get(7)?,
                })
            },
        )
        .optional()?
        .unwrap_or_default();
    // Historie: nur vergleichbare Einheiten der letzten zwoelf Wochen
    // (docs/sportwissen.md E6): Dauer +-20 %, Schlagzahl +-2/min und Drag +-10
    // (die beiden letzten nur, wenn beide Werte vorliegen). Hoechstens 4.
    let mut stmt = conn.prepare(
        "SELECT e.split_500m_s, e.avg_power_w, e.peak_force_n FROM erg_detail e JOIN einheit ac ON ac.id = e.activity_id
         WHERE ac.sport_type = 'rowing' AND ac.start_time < ?1 AND ac.start_time >= ?5 AND e.split_500m_s IS NOT NULL
           AND ac.zeit_s BETWEEN ?2 * 0.8 AND ?2 * 1.2
           AND (?3 IS NULL OR e.stroke_rate_avg IS NULL OR ABS(e.stroke_rate_avg - ?3) <= 2)
           AND (?4 IS NULL OR e.drag_factor IS NULL OR ABS(e.drag_factor - ?4) <= 10)
         ORDER BY ac.start_time DESC LIMIT 4",
    )?;
    let hist: Vec<(f64, Option<f64>, Option<f64>)> = stmt
        .query_map(params![a.start_time, a.duration_s, erg.spm, erg.drag, ctx.von(FORM_TAGE)], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let paces: Vec<f64> = conn
        .prepare("SELECT value FROM activity_samples WHERE activity_id = ?1 AND field = 'erg_pace_s500' ORDER BY seq")?
        .query_map(params![a.id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let pace_sd = (paces.len() >= 20).then(|| {
        let m = paces.iter().sum::<f64>() / paces.len() as f64;
        (paces.iter().map(|p| (p - m) * (p - m)).sum::<f64>() / paces.len() as f64).sqrt()
    });
    // Arbeit pro Schlag (J) = Watt x 60 / Schlagzahl (docs/sportwissen.md)
    let joule_pro_schlag = match (erg.watt, erg.spm) {
        (Some(w), Some(spm)) if spm > 0.0 => Some(w * 60.0 / spm),
        _ => None,
    };
    let basis = json!({
        "avg_heart_rate": a.avg_heart_rate,
        "stroke_paces_n": paces.len(),
        "pace_sd_s500": pace_sd,
        // Zuglaenge/Kraft/Peak-Position liefert das Concept2-Logbook nicht;
        // Quelle ist erst eine spaetere PM5-Bluetooth-Anbindung.
        "technik_quelle": "nur PM5-Bluetooth",
        "distance_km": de(a.distance_m.unwrap_or(0.0) / 1000.0, 1),
        "duration_s": a.duration_s,
        "split_500m_s": erg.split,
        "avg_power_w": erg.watt,
        "drag_factor": erg.drag,
        "stroke_count": erg.zuege,
        "stroke_length_cm": erg.laenge,
        "peak_force_n": erg.kraft,
        "peak_force_position_pct": erg.peak_pos,
        "work_per_stroke_j": joule_pro_schlag.map(|j| j.round()),
        "previous_splits_500m_s": hist.iter().map(|h| h.0).collect::<Vec<_>>(),
        "vergleich": "ähnliche Einheiten der letzten zwölf Wochen: Dauer ±20 %, Schlagzahl ±2, Drag ±10",
    });

    let split_text = |s: f64| {
        let zehntel = (s * 10.0).round();
        format!("{}:{:04.1}", (zehntel / 600.0) as i64, zehntel % 600.0 / 10.0).replace('.', ",")
    };
    let mut kopf = format!("Du bist {} in {} gerudert", km(a.distance_m.unwrap_or(0.0)), dauer(a.duration_s));
    if let Some(s) = erg.split {
        kopf += &format!(", im Schnitt {} pro 500 m", split_text(s));
    }
    if let Some(r) = erg.spm {
        kopf += &format!(" bei {} Schlägen pro Minute", de(r, 0));
    }
    kopf += ".";
    kopf += &ctx.puls_satz();

    let n = hist.len();
    let mittel = |f: &dyn Fn(&(f64, Option<f64>, Option<f64>)) -> Option<f64>| {
        let w: Vec<f64> = hist.iter().filter_map(f).collect();
        (!w.is_empty()).then(|| w.iter().sum::<f64>() / w.len() as f64)
    };
    if let Some(s) = erg.split {
        let bezug = if n == 1 { "bei deiner letzten ähnlichen Einheit".to_string() } else { format!("bei deinen letzten {n} ähnlichen Einheiten") };
        match mittel(&|h| Some(h.0)).map(|p| s - p) {
            Some(d) if d <= -0.5 => {
                let watt = match (erg.watt, mittel(&|h| h.1)) {
                    (Some(w), Some(v)) if w - v >= 1.0 => format!(" Das sind {} Watt nach zuvor {}.", de(w, 0), de(v, 0)),
                    _ => String::new(),
                };
                b.gut(Bezug::Allgemein, "Allgemein", format!("Du warst {} Sekunden pro 500 m schneller als {bezug}.{watt}", de(-d, 1)), None);
            }
            // Langsamer ist ohne Planbezug kein Fehler (lockere Einheit?).
            Some(d) if d >= 0.5 => b.hinweis(format!(
                "Du warst {} Sekunden pro 500 m langsamer als {bezug}. War die Einheit locker gedacht, ist das genau richtig.",
                de(d, 1)
            )),
            Some(_) => b.gut(Bezug::Allgemein, "Allgemein", format!("Dein Tempo entsprach dem Niveau der letzten zwölf Wochen, verglichen mit {}.", if n == 1 { "einer ähnlichen Einheit".into() } else { format!("{n} ähnlichen Einheiten") }), None),
            None => b.hinweis("In den letzten zwölf Wochen gab es keine ähnliche Einheit zum Vergleichen. Verglichen wird nur, was in Dauer, Schlagzahl und Widerstand zusammenpasst."),
        }
    }
    if let Some(sd) = pace_sd {
        // Nur Beobachtung, keine Wertung (docs/sportwissen.md E7).
        b.hinweis(format!("Dein Tempo schwankte von Schlag zu Schlag im Mittel um {} Sekunden pro 500 m.", de(sd, 1)));
    }
    // Technikwerte nur aus PM5-Bluetooth, ohne Absolut-Zielbereiche (E2-E4).
    if let Some(l) = erg.laenge {
        b.hinweis(format!("Deine Zuglänge lag bei {} cm.", de(l, 0)));
    }
    if let Some(f) = erg.kraft {
        let v = mittel(&|h| h.2).map(|v| format!(", bei ähnlichen Einheiten zuvor bei {}", de(v, 0))).unwrap_or_default();
        let wo = erg.peak_pos.map(|p| format!(" Sie kam nach {} % des Zugs.", de(p, 0))).unwrap_or_default();
        b.hinweis(format!("Deine höchste Zugkraft lag bei {} Newton{v}.{wo}", de(f, 0)));
    }
    Ok(("erg".to_string(), kopf, basis))
}

fn evaluate_default(ctx: &Ctx) -> Teil {
    let a = ctx.a;
    let basis = json!({
        "sport_type": a.sport_type,
        "duration_s": a.duration_s,
        "distance_m": a.distance_m,
        "calories_kcal": a.calories_kcal,
        "avg_hr": a.avg_heart_rate,
    });
    let mut kopf = format!("{}: {}", sportart::bezeichnung(&a.sport_type, a.source_sport.as_deref()), dauer(a.duration_s));
    if let Some(d) = a.distance_m.filter(|d| *d > 0.0) {
        kopf += &format!(", {}", km(d));
        if a.sport_type == "cycling" && a.duration_s > 0.0 {
            kopf += &format!(", im Schnitt {} km/h", de(d / a.duration_s * 3.6, 1));
        }
    }
    kopf += ".";
    kopf += &ctx.puls_satz();
    ("default".to_string(), kopf, basis)
}

/// "einmal", "2 Mal", "1,5 Mal"
fn mal(n: f64) -> String {
    if (n - 1.0).abs() < 0.05 { "einmal".into() } else { format!("{} Mal", kurz(n)) }
}

/// FIRST-Rahmen fuer Marathons: 3 Laeufe + 2 Cross-Einheiten pro Woche [FIRST].
/// Bewertet nur den Teil, zu dem die aktuelle Einheit gehoert.
fn regel_first_struktur(ctx: &Ctx, s: &Saisonziel, b: &mut Bewertung, basis: &mut Value) -> Result<(), Error> {
    let sport = ctx.a.sport_type.as_str();
    let ist_lauf = sport == "running";
    let ist_cross = CROSS.contains(&sport);
    if !ist_lauf && !ist_cross {
        return Ok(());
    }
    let wochen = ctx.wochen_basis()?;
    let laeufe = ctx.anzahl(&["running"], 28)? as f64 / wochen;
    let cross = ctx.anzahl(&CROSS, 28)? as f64 / wochen;
    if ist_lauf {
        let satz = format!("In den letzten vier Wochen bist du im Schnitt {} pro Woche gelaufen.", mal(laeufe));
        if laeufe + 0.05 >= FIRST_LAEUFE {
            b.gut(Bezug::Saisonziel, &s.title, format!("{satz} Drei gezielte Läufe pro Woche reichen im Marathonprogramm FIRST als Grundlage."), Some("FIRST"));
        } else {
            b.besser(Bezug::Saisonziel, &s.title, format!("{satz} Das Marathonprogramm FIRST plant drei gezielte Läufe pro Woche."), Some("FIRST"));
        }
    } else {
        b.gut(
            Bezug::Saisonziel,
            &s.title,
            format!("Rudern und Radfahren ergänzen dein Lauftraining: im Schnitt {} pro Woche. Das Marathonprogramm FIRST plant zwei solche Einheiten neben drei Läufen.", mal(cross)),
            Some("FIRST"),
        );
    }
    if let Value::Object(m) = basis {
        m.insert(
            "week_structure_4w".into(),
            json!({"weeks": wochen, "runs_per_week": (laeufe * 10.0).round() / 10.0, "cross_per_week": (cross * 10.0).round() / 10.0}),
        );
    }
    Ok(())
}

/// Eigener Zeitrahmen (z. B. 4 Tage, 6-8 h pro Woche). Keine Sportregel,
/// sondern die eigene Vorgabe; meldet sich nur bei Ueberschreitung.
fn regel_budget(ctx: &Ctx, s: &Saisonziel, b: &mut Bewertung, basis: &mut Value) -> Result<(), Error> {
    let Some(budget) = &s.budget else { return Ok(()) };
    let wd = ctx.start.weekday().num_days_from_monday() as i64;
    let montag = (ctx.start - Duration::days(wd)).date_naive().and_hms_opt(0, 0, 0).unwrap().and_utc();
    let (sek, tage): (f64, i64) = ctx.conn.query_row(
        "SELECT COALESCE(SUM(zeit_s), 0), COUNT(DISTINCT substr(start_time, 1, 10)) FROM einheit
         WHERE start_time >= ?1 AND start_time < ?2",
        params![ts(montag), ctx.bis],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let stunden = sek / 3600.0;
    let mut zuviel = Vec::new();
    if let Some(max) = budget.hours_max.filter(|m| stunden > *m) {
        zuviel.push(format!("{} Stunden trainiert (dein Rahmen: höchstens {})", kurz(stunden), kurz(max)));
    }
    if let Some(d) = budget.days_per_week.filter(|d| tage > *d as i64) {
        zuviel.push(format!("an {tage} Tagen (dein Rahmen: {d})"));
    }
    if !zuviel.is_empty() {
        b.besser(
            Bezug::Saisonziel,
            "Dein Wochenrahmen",
            format!("Diese Woche hast du schon {}{}. Plane für den Rest der Woche eher Pause oder lockere Einheiten.", zuviel.join(", "), if stunden <= budget.hours_max.unwrap_or(f64::MAX) { " trainiert" } else { "" }),
            None,
        );
    }
    if let Value::Object(m) = basis {
        m.insert("week_so_far".into(), json!({"hours": (stunden * 10.0).round() / 10.0, "days": tage}));
    }
    Ok(())
}
