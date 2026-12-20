//! Evaluatoren je Sportart. Jede Analyse sagt, was gut war und was besser
//! geht, einmal allgemein und einmal mit Blick auf die Ziele (Saisonziel und
//! dauerhafte Richtung). Jede Wertung nennt ihre Zahlenbasis und, wo es eine
//! sportfachliche Regel ist, die Quelle aus docs/sportwissen.md. Ohne Quelle
//! werden Werte nur gezeigt, nicht bewertet.

use chrono::{DateTime, Datelike, Duration, Utc};
use serde_json::{Value, json};
use sportpult_core::rusqlite::{Connection, OptionalExtension, params};

use crate::bewertung::{Bewertung, Bezug};
use crate::ziele::{self, Saisonziel, Ziele};

#[derive(Debug, Clone)]
pub struct Verdict {
    pub kind: String,
    pub verdict: String,
    pub basis: Value,
    pub suggestions: Option<String>,
}

// Regel-Konstanten mit Quelle (docs/sportwissen.md)
/// Laufumfang: mehr als 30 % Steigerung in 2 Wochen ging mit mehr Verletzungen einher [Nielsen 2014].
pub const UMFANG_WARNSCHWELLE: f64 = 0.30;
/// Mindest-Umfang der Vergleichs-2-Wochen, damit eine Prozentangabe sinnvoll ist (eigene Festlegung, keine Sportregel).
pub const UMFANG_MIN_BASIS_KM: f64 = 5.0;
/// FIRST: 3 Laeufe + 2 Cross-Einheiten pro Woche [FIRST].
pub const FIRST_LAEUFE: f64 = 3.0;
pub const FIRST_CROSS: f64 = 2.0;
/// 70-90 % der Ausdauerzeit locker [Stoeggl 2015]; obere Grenze fuer "hart" daher 30 %.
pub const HART_ANTEIL_MAX: f64 = 0.30;
/// Epley-Schaetzung nur bis 10 Wiederholungen [LeSuer 1997].
pub const E1RM_MAX_WDH: i64 = 10;

/// Sportarten, die im FIRST-Rahmen als Cross-Training zaehlen.
const CROSS: [&str; 2] = ["rowing", "cycling"];

fn de1(x: f64) -> String {
    format!("{:.1}", x).replace('.', ",")
}

fn de0(x: f64) -> String {
    format!("{:.0}", x).replace('.', ",")
}

/// Sekunden als m:ss, z. B. 300 -> "5:00".
fn mmss(total_s: f64) -> String {
    let s = total_s.round() as i64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Pace in Sekunden pro km; None ohne Strecke.
pub fn pace_s_per_km(duration_s: f64, distance_m: Option<f64>) -> Option<f64> {
    match distance_m {
        Some(d) if d > 0.0 => Some(duration_s / (d / 1000.0)),
        _ => None,
    }
}

/// Geschaetztes 1RM nach Epley: Gewicht x (1 + Wdh/30), nur 1-10 Wdh. [LeSuer 1997].
pub fn e1rm_epley(weight_kg: f64, reps: i64) -> Option<f64> {
    if weight_kg > 0.0 && (1..=E1RM_MAX_WDH).contains(&reps) {
        Some(if reps == 1 { weight_kg } else { weight_kg * (1.0 + reps as f64 / 30.0) })
    } else {
        None
    }
}

fn ts(t: DateTime<Utc>) -> String {
    t.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

pub struct ActivityRow {
    pub id: i64,
    pub start_time: String,
    pub duration_s: f64,
    pub sport_type: String,
    pub distance_m: Option<f64>,
    pub calories_kcal: Option<f64>,
    pub avg_heart_rate: Option<i64>,
    pub max_heart_rate: Option<i64>,
    pub elevation_gain_m: Option<f64>,
}

pub fn load_activity(conn: &Connection, id: i64) -> Result<Option<ActivityRow>, sportpult_core::rusqlite::Error> {
    conn.query_row(
        "SELECT id, start_time, duration_s, sport_type, distance_m, calories_kcal, avg_heart_rate, max_heart_rate, elevation_gain_m FROM activity WHERE id = ?1",
        params![id],
        |r| {
            Ok(ActivityRow {
                id: r.get(0)?,
                start_time: r.get(1)?,
                duration_s: r.get(2)?,
                sport_type: r.get(3)?,
                distance_m: r.get(4)?,
                calories_kcal: r.get(5)?,
                avg_heart_rate: r.get(6)?,
                max_heart_rate: r.get(7)?,
                elevation_gain_m: r.get(8)?,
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

    /// Saisonziel-Label, z. B. "Marathon Passau (noch 43 Wochen)".
    fn saison_label(&self, s: &Saisonziel) -> String {
        format!("{} (noch {} Wochen)", s.title, s.wochen_bis(self.start))
    }

    /// Zeile mit allen aktiven Zielen fuer diese Sportart.
    fn zielzeile(&self) -> Option<String> {
        let mut teile = Vec::new();
        if let Some(s) = &self.ziele.saison {
            let mut t = format!(
                "{} am {} (noch {} Wochen",
                s.title,
                s.target_date.format("%d.%m.%Y"),
                s.wochen_bis(self.start)
            );
            if let Some(p) = s.zielpace_s_per_km() {
                t.push_str(&format!(", Zielpace {} min/km", mmss(p)));
            }
            t.push(')');
            teile.push(t);
        }
        let richtungen = self.ziele.richtungen_fuer(&self.a.sport_type);
        if !richtungen.is_empty() {
            teile.push(format!(
                "Richtung: {}",
                richtungen.iter().map(|r| r.title.as_str()).collect::<Vec<_>>().join(", ")
            ));
        }
        if teile.is_empty() {
            None
        } else {
            Some(format!("Zielbezug: {}.", teile.join("; ")))
        }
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
    fn lauf_km(&self, von: &str, bis: &str) -> Result<f64, sportpult_core::rusqlite::Error> {
        let m: f64 = self.conn.query_row(
            "SELECT COALESCE(SUM(distance_m), 0) FROM activity WHERE sport_type = 'running' AND start_time > ?1 AND start_time <= ?2",
            params![von, bis],
            |r| r.get(0),
        )?;
        Ok(m / 1000.0)
    }

    /// Anzahl Wochen, ueber die der 4-Wochen-Schnitt gebildet wird: weniger,
    /// wenn die Datenbank noch keine 4 Wochen Daten hat (Erst-Sync).
    fn wochen_basis(&self) -> Result<f64, sportpult_core::rusqlite::Error> {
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

    fn anzahl(&self, sportarten: &[&str], tage: i64) -> Result<i64, sportpult_core::rusqlite::Error> {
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
}

/// Waehlt den Evaluator nach Sportart und liefert die Bewertung.
pub fn evaluate(conn: &Connection, a: &ActivityRow, now: DateTime<Utc>) -> Result<Verdict, sportpult_core::rusqlite::Error> {
    let ctx = Ctx::new(conn, a, now);
    let mut b = Bewertung::default();
    let (kind, kopf, mut basis) = match a.sport_type.as_str() {
        "running" => evaluate_run(&ctx, &mut b)?,
        "strength" => evaluate_strength(&ctx, &mut b)?,
        "rowing" => evaluate_erg(&ctx, &mut b)?,
        other => evaluate_default(&ctx, other),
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

fn evaluate_run(ctx: &Ctx, b: &mut Bewertung) -> Result<Teil, sportpult_core::rusqlite::Error> {
    let a = ctx.a;
    let conn = ctx.conn;
    let (count, total_m, longest_m, hm_6w): (i64, f64, f64, f64) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(distance_m), 0), COALESCE(MAX(distance_m), 0), COALESCE(SUM(elevation_gain_m), 0) FROM activity
         WHERE sport_type = 'running' AND start_time >= ?1 AND start_time < ?2 AND distance_m IS NOT NULL",
        params![ctx.von(42), ctx.bis],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let km = a.distance_m.unwrap_or(0.0) / 1000.0;
    let pace_s = pace_s_per_km(a.duration_s, a.distance_m);
    let pace_txt = pace_s.map(mmss).unwrap_or_else(|| "-".to_string());
    // Laengster Lauf nur, wenn er alle anderen der 6 Wochen uebertrifft (kein Gleichstand).
    let longest_other: f64 = conn.query_row(
        "SELECT COALESCE(MAX(distance_m), 0) FROM activity
         WHERE sport_type = 'running' AND id != ?3 AND start_time >= ?1 AND start_time < ?2",
        params![ctx.von(42), ctx.bis, a.id],
        |r| r.get(0),
    )?;
    let is_longest = a.distance_m.map(|d| d > longest_other).unwrap_or(false);

    let mut kopf = format!(
        "Lauf ueber {} km in {} min (Schnitt {} min/km), {} Hoehenmeter.",
        de1(km),
        de0(a.duration_s / 60.0),
        pace_txt,
        de0(a.elevation_gain_m.unwrap_or(0.0))
    );
    if let Some(hr) = a.avg_heart_rate {
        kopf.push_str(&format!(" Puls im Schnitt {}.", hr));
    }
    kopf.push_str(&format!(
        " In den letzten 6 Wochen {} Laeufe mit {} km gesamt.",
        count,
        de1(total_m / 1000.0)
    ));

    // Allgemein: laengster Lauf (reine Einordnung)
    if is_longest && count > 1 {
        b.gut(Bezug::Allgemein, "Allgemein", format!("Laengster Lauf der letzten 6 Wochen ({} km).", de1(km)), None);
    }

    // Allgemein: Umfangssprung (letzte 14 Tage gegen die 14 Tage davor) [Nielsen 2014]
    let km_2w = ctx.lauf_km(&ctx.von(14), &ctx.von(0))?;
    let km_vor = ctx.lauf_km(&ctx.von(28), &ctx.von(14))?;
    let steigerung = if km_vor >= UMFANG_MIN_BASIS_KM { Some(km_2w / km_vor - 1.0) } else { None };
    if let Some(st) = steigerung {
        if st > UMFANG_WARNSCHWELLE {
            b.besser(
                Bezug::Allgemein,
                "Allgemein",
                format!(
                    "Laufumfang der letzten 2 Wochen {} km, {} % mehr als die 2 Wochen davor ({} km). Mehr als 30 % in 2 Wochen ging in Studien mit mehr Laufverletzungen einher; die naechsten Tage nicht weiter steigern.",
                    de1(km_2w),
                    de0(st * 100.0),
                    de1(km_vor)
                ),
                Some("Nielsen 2014"),
            );
        } else if st > 0.0 {
            b.gut(
                Bezug::Allgemein,
                "Allgemein",
                format!(
                    "Umfang gesteigert ({} km in 2 Wochen, +{} %), unter der Warnschwelle von 30 %.",
                    de1(km_2w),
                    de0(st * 100.0)
                ),
                Some("Nielsen 2014"),
            );
        }
    }

    let mut basis = json!({
        "distance_km": de1(km),
        "duration_s": a.duration_s,
        "pace_min_per_km": pace_txt,
        "pace_s_per_km": pace_s.map(|p| p.round()),
        "elevation_m": a.elevation_gain_m,
        "avg_hr": a.avg_heart_rate,
        "runs_last_6_weeks": count,
        "total_km_last_6_weeks": de1(total_m / 1000.0),
        "longest_km_last_6_weeks": de1(longest_m / 1000.0),
        "elevation_m_last_6_weeks": hm_6w,
        "km_last_2_weeks": de1(km_2w),
        "km_2_weeks_before": de1(km_vor),
        "volume_change_pct": steigerung.map(|s| (s * 100.0).round()),
    });

    // Saisonziel mit Zielzeit: Anteil Laufzeit schneller als Zielpace (4 Wochen).
    // Schneller als Wettkampf-Pace ist sicher nicht locker; ist dieser Anteil
    // groesser als 30 %, liegt die Verteilung ausserhalb von 70-90 % locker [Stoeggl 2015].
    if let Some(s) = ctx.ziele.saison.as_ref().filter(|s| s.ist_sportart("running")) {
        let label = ctx.saison_label(s);
        if let Some(zp) = s.zielpace_s_per_km() {
            if let Some(p) = pace_s {
                let diff = p - zp;
                ctx_hinweis_pace(b, p, zp, diff);
            }
            let (zeit_ges, zeit_hart): (f64, f64) = conn.query_row(
                "SELECT COALESCE(SUM(duration_s), 0),
                        COALESCE(SUM(CASE WHEN duration_s / (distance_m / 1000.0) < ?3 THEN duration_s ELSE 0 END), 0)
                 FROM activity WHERE sport_type = 'running' AND distance_m > 0 AND start_time > ?1 AND start_time < ?2",
                params![ctx.von(28), ctx.bis, zp],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let laeufe_4w = ctx.anzahl(&["running"], 28)?;
            if zeit_ges > 0.0 && laeufe_4w >= 3 {
                let anteil = zeit_hart / zeit_ges;
                if anteil > HART_ANTEIL_MAX {
                    b.besser(
                        Bezug::Saisonziel,
                        &label,
                        format!(
                            "{} % deiner Laufzeit der letzten 4 Wochen war schneller als die Zielpace {} min/km. Bei Ausdauersportlern sind 70-90 % locker ueblich; mehr Laeufe ruhig laufen.",
                            de0(anteil * 100.0),
                            mmss(zp)
                        ),
                        Some("Stoeggl 2015"),
                    );
                } else {
                    b.gut(
                        Bezug::Saisonziel,
                        &label,
                        format!(
                            "Nur {} % der Laufzeit der letzten 4 Wochen war schneller als die Zielpace, der Grossteil also nicht hart.",
                            de0(anteil * 100.0)
                        ),
                        Some("Stoeggl 2015"),
                    );
                }
                if let Value::Object(m) = &mut basis {
                    m.insert("share_faster_than_target_pace_4w".into(), json!((anteil * 100.0).round()));
                }
            }
        }
    }

    // Dauerhafte Richtung (z. B. Trailrunning): Hoehenmeter und lange Laeufe
    // als Beobachtung. Waehrend eines Lauf-Saisonziels hat dieses Vorrang.
    for r in ctx.ziele.richtungen_fuer("running") {
        let saison_lauf = ctx.ziele.saison.as_ref().map(|s| s.ist_sportart("running")).unwrap_or(false);
        let mut t = format!(
            "{}: {} Hoehenmeter heute, {} in 6 Wochen.",
            r.title,
            de0(a.elevation_gain_m.unwrap_or(0.0)),
            de0(hm_6w)
        );
        if saison_lauf {
            t.push_str(" Bis zum Saisonziel steht es im Vordergrund; die Richtung laeuft mit.");
        }
        b.hinweis(t);
    }

    Ok(("run".to_string(), kopf, basis))
}

/// Pace gegen Zielpace als reine Rechnung (keine Wertung: ohne Planbezug ist
/// nicht bekannt, ob die Einheit locker oder schnell sein sollte).
fn ctx_hinweis_pace(b: &mut Bewertung, pace: f64, zielpace: f64, diff: f64) {
    let rel = if diff.abs() < 1.0 {
        "genau Zielpace".to_string()
    } else if diff > 0.0 {
        format!("{} s/km langsamer als die Zielpace {}", de0(diff), mmss(zielpace))
    } else {
        format!("{} s/km schneller als die Zielpace {}", de0(-diff), mmss(zielpace))
    };
    b.hinweis(format!("Pace {} min/km, {}.", mmss(pace), rel));
}

fn evaluate_strength(ctx: &Ctx, b: &mut Bewertung) -> Result<Teil, sportpult_core::rusqlite::Error> {
    let a = ctx.a;
    let conn = ctx.conn;
    // Saetze dieser Einheit
    let mut stmt = conn.prepare(
        "SELECT s.exercise_id, COALESCE(e.canonical_name, 'unbekannt'), s.reps, s.weight_kg
         FROM strength_set s LEFT JOIN exercise e ON e.id = s.exercise_id
         WHERE s.activity_id = ?1 ORDER BY s.exercise_id, s.set_number",
    )?;
    let saetze: Vec<(Option<i64>, String, Option<i64>, Option<f64>)> = stmt
        .query_map(params![a.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<_, _>>()?;
    let total_volume: f64 = saetze
        .iter()
        .map(|s| s.2.unwrap_or(0) as f64 * s.3.unwrap_or(0.0))
        .sum();

    // Uebungen in Reihenfolge des ersten Auftretens
    let mut uebungen: Vec<(Option<i64>, String)> = Vec::new();
    for s in &saetze {
        if !uebungen.iter().any(|u| u.0 == s.0) {
            uebungen.push((s.0, s.1.clone()));
        }
    }

    let mut ex_json = Vec::new();
    for (ex_id, name) in &uebungen {
        let eigene: Vec<&(Option<i64>, String, Option<i64>, Option<f64>)> = saetze.iter().filter(|s| s.0 == *ex_id).collect();
        let e1rm = eigene
            .iter()
            .filter_map(|s| e1rm_epley(s.3.unwrap_or(0.0), s.2.unwrap_or(0)))
            .fold(None, |acc: Option<f64>, x| Some(acc.map_or(x, |m| m.max(x))));
        let max_wdh_ohne_gewicht = eigene
            .iter()
            .filter(|s| s.3.unwrap_or(0.0) <= 0.0)
            .filter_map(|s| s.2)
            .max();
        // Bisherige Bestwerte derselben Uebung vor dieser Einheit
        let (prev_e1rm, prev_wdh) = match ex_id {
            Some(id) => {
                let mut st = conn.prepare(
                    "SELECT s.reps, s.weight_kg FROM strength_set s JOIN activity ac ON ac.id = s.activity_id
                     WHERE s.exercise_id = ?1 AND s.activity_id != ?2 AND ac.start_time < ?3",
                )?;
                let alt: Vec<(Option<i64>, Option<f64>)> = st
                    .query_map(params![id, a.id, a.start_time], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<Result<_, _>>()?;
                let pe = alt
                    .iter()
                    .filter_map(|s| e1rm_epley(s.1.unwrap_or(0.0), s.0.unwrap_or(0)))
                    .fold(None, |acc: Option<f64>, x| Some(acc.map_or(x, |m| m.max(x))));
                let pw = alt.iter().filter(|s| s.1.unwrap_or(0.0) <= 0.0).filter_map(|s| s.0).max();
                (pe, pw)
            }
            None => (None, None),
        };
        if let (Some(now_v), Some(prev)) = (e1rm, prev_e1rm) {
            if now_v > prev + 0.05 {
                b.gut(
                    Bezug::Allgemein,
                    "Allgemein",
                    format!("Neuer Bestwert {}: geschaetztes 1RM {} kg (vorher {} kg).", name, de1(now_v), de1(prev)),
                    Some("LeSuer 1997"),
                );
            } else {
                b.hinweis(format!("{}: geschaetztes 1RM {} kg, Bestwert bisher {} kg.", name, de1(now_v), de1(prev)));
            }
        }
        if let (Some(w), Some(pw)) = (max_wdh_ohne_gewicht, prev_wdh) {
            if w > pw {
                b.gut(
                    Bezug::Allgemein,
                    "Allgemein",
                    format!("Neuer Wiederholungs-Bestwert {}: {} (vorher {}).", name, w, pw),
                    None,
                );
            }
        }
        ex_json.push(json!({
            "name": name,
            "sets": eigene.len(),
            "volume_kg": de1(eigene.iter().map(|s| s.2.unwrap_or(0) as f64 * s.3.unwrap_or(0.0)).sum::<f64>()),
            "top_weight_kg": eigene.iter().filter_map(|s| s.3).fold(None, |acc: Option<f64>, x| Some(acc.map_or(x, |m| m.max(x)))),
            "e1rm_kg": e1rm.map(|v| (v * 10.0).round() / 10.0),
            "e1rm_best_before_kg": prev_e1rm.map(|v| (v * 10.0).round() / 10.0),
        }));
    }

    // Saetze je Muskelgruppe in den letzten 7 Tagen (aus exercise.muscle_groups).
    // Nur gezaehlt, nicht bewertet: eine belegte Zielmenge haengt vom Plan ab.
    let mut st = conn.prepare(
        "SELECT e.muscle_groups FROM strength_set s JOIN activity ac ON ac.id = s.activity_id
         JOIN exercise e ON e.id = s.exercise_id
         WHERE ac.start_time >= ?1 AND ac.start_time < ?2 AND COALESCE(s.reps, 0) > 0",
    )?;
    let gruppen_roh: Vec<String> = st
        .query_map(params![ctx.von(7), ctx.bis], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut gruppen: Vec<(String, i64)> = Vec::new();
    for g in gruppen_roh {
        let liste: Vec<String> = serde_json::from_str(&g).unwrap_or_default();
        for m in liste {
            match gruppen.iter_mut().find(|x| x.0 == m) {
                Some(x) => x.1 += 1,
                None => gruppen.push((m, 1)),
            }
        }
    }
    gruppen.sort_by(|x, y| y.1.cmp(&x.1).then(x.0.cmp(&y.0)));
    if !gruppen.is_empty() {
        b.hinweis(format!(
            "Saetze je Muskelgruppe (7 Tage): {}.",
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

    let mut kopf = format!(
        "Kraft-Einheit mit {} Uebungen und {} Saetzen, Gesamtvolumen {} kg.",
        uebungen.len(),
        saetze.len(),
        de1(total_volume)
    );
    if days_since >= 0 {
        kopf.push_str(&format!(" Letzte Kraft-Einheit vor {} Tagen.", days_since));
    }

    // Saisonziel Ausdauer: Kraft parallel hilft [Berryman 2018]
    if let Some(s) = ctx.ziele.saison.as_ref() {
        let n = ctx.anzahl(&["strength"], 28)?;
        b.gut(
            Bezug::Saisonziel,
            &ctx.saison_label(s),
            format!(
                "Kraft parallel zum Ausdauertraining ({} Einheiten in 4 Wochen): verbessert die Ausdauerleistung moderat, Maximalkraft am staerksten.",
                n
            ),
            Some("Berryman 2018"),
        );
    }

    let basis = json!({
        "exercises": ex_json,
        "sets": saetze.len(),
        "total_volume_kg": de1(total_volume),
        "days_since_last_strength": days_since,
        "duration_s": a.duration_s,
        "sets_per_muscle_group_7d": gruppen.iter().map(|g| json!({"group": g.0, "sets": g.1})).collect::<Vec<_>>(),
    });
    Ok(("strength".to_string(), kopf, basis))
}

fn evaluate_erg(ctx: &Ctx, b: &mut Bewertung) -> Result<Teil, sportpult_core::rusqlite::Error> {
    let a = ctx.a;
    let conn = ctx.conn;
    let erg: Option<(Option<f64>, Option<f64>, Option<f64>, Option<i64>, Option<f64>, Option<f64>, Option<f64>, Option<f64>)> = conn
        .query_row(
            "SELECT split_500m_s, avg_power_w, drag_factor, stroke_count, stroke_rate_avg,
                    stroke_length_cm, peak_force_n, peak_force_position_pct
             FROM erg_detail WHERE activity_id = ?1",
            params![a.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)),
        )
        .optional()?;
    // Historie: nur vergleichbare Erg-Einheiten (docs/sportwissen.md E6):
    // Dauer +-20 %, Schlagzahl +-2/min und Drag +-10 (die beiden letzten nur,
    // wenn beide Werte vorliegen). Hoechstens 4.
    let rate_now: Option<f64> = erg.as_ref().and_then(|e| e.4);
    let drag_now: Option<f64> = erg.as_ref().and_then(|e| e.2);
    let mut stmt = conn.prepare(
        "SELECT e.split_500m_s, e.avg_power_w, e.peak_force_n FROM erg_detail e JOIN activity ac ON ac.id = e.activity_id
         WHERE ac.sport_type = 'rowing' AND ac.start_time < ?1 AND e.split_500m_s IS NOT NULL
           AND ac.duration_s BETWEEN ?2 * 0.8 AND ?2 * 1.2
           AND (?3 IS NULL OR e.stroke_rate_avg IS NULL OR ABS(e.stroke_rate_avg - ?3) <= 2)
           AND (?4 IS NULL OR e.drag_factor IS NULL OR ABS(e.drag_factor - ?4) <= 10)
         ORDER BY ac.start_time DESC LIMIT 4",
    )?;
    let hist: Vec<(f64, Option<f64>, Option<f64>)> = stmt
        .query_map(params![a.start_time, a.duration_s, rate_now, drag_now], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let paces: Vec<f64> = conn
        .prepare("SELECT value FROM activity_samples WHERE activity_id = ?1 AND field = 'erg_pace_s500' ORDER BY seq")?
        .query_map(params![a.id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let pace_sd = if paces.len() >= 20 {
        let m = paces.iter().sum::<f64>() / paces.len() as f64;
        Some((paces.iter().map(|p| (p - m) * (p - m)).sum::<f64>() / paces.len() as f64).sqrt())
    } else {
        None
    };
    let dist_km = a.distance_m.unwrap_or(0.0) / 1000.0;
    // Arbeit pro Schlag (J) = Watt x 60 / Schlagzahl (docs/sportwissen.md)
    let joule_pro_schlag = erg.as_ref().and_then(|e| match (e.1, e.4) {
        (Some(w), Some(spm)) if spm > 0.0 => Some(w * 60.0 / spm),
        _ => None,
    });
    let basis = json!({
        "avg_heart_rate": a.avg_heart_rate,
        "stroke_paces_n": paces.len(),
        "pace_sd_s500": pace_sd,
        // Zuglaenge/Kraft/Peak-Position liefert das Concept2-Logbook nicht;
        // Quelle ist erst eine spaetere PM5-Bluetooth-Anbindung.
        "technik_quelle": "nur PM5-Bluetooth",
        "distance_km": de1(dist_km),
        "duration_s": a.duration_s,
        "split_500m_s": erg.as_ref().and_then(|e| e.0),
        "avg_power_w": erg.as_ref().and_then(|e| e.1),
        "drag_factor": erg.as_ref().and_then(|e| e.2),
        "stroke_count": erg.as_ref().and_then(|e| e.3),
        "stroke_length_cm": erg.as_ref().and_then(|e| e.5),
        "peak_force_n": erg.as_ref().and_then(|e| e.6),
        "peak_force_position_pct": erg.as_ref().and_then(|e| e.7),
        "work_per_stroke_j": joule_pro_schlag.map(|j| j.round()),
        "previous_splits_500m_s": hist.iter().map(|h| h.0).collect::<Vec<_>>(),
        "vergleich": "aehnliche Einheiten: Dauer +-20 %, Schlagzahl +-2, Drag +-10",
    });
    let mut v = format!("Erg ueber {} km in {} min.", de1(dist_km), de0(a.duration_s / 60.0));
    if let Some((split, power, drag, strokes, rate, len_cm, force_n, pos_pct)) = &erg {
        if let Some(s) = split {
            v.push_str(&format!(" 500-m-Split {} s.", de1(*s)));
            if !hist.is_empty() {
                let prev = hist.iter().map(|h| h.0).sum::<f64>() / hist.len() as f64;
                let delta = s - prev;
                if delta.abs() >= 0.5 {
                    v.push_str(&format!(
                        " ({} s {} als der Schnitt der letzten {} aehnlichen Einheiten)",
                        de1(delta.abs()),
                        if delta < 0.0 { "schneller" } else { "langsamer" },
                        hist.len()
                    ));
                    if delta < 0.0 {
                        b.gut(
                            Bezug::Allgemein,
                            "Allgemein",
                            format!(
                                "{} s/500 m schneller als der Schnitt der letzten {} aehnlichen Einheiten.",
                                de1(-delta),
                                hist.len()
                            ),
                            None,
                        );
                    } else {
                        // Langsamer ist ohne Planbezug kein Fehler (lockere Einheit?).
                        b.hinweis(format!(
                            "{} s/500 m langsamer als aehnliche Einheiten; ob das gewollt war, kann Sportpult erst mit Trainingsplan beurteilen.",
                            de1(delta)
                        ));
                    }
                } else {
                    v.push_str(&format!(" (wie der Schnitt der letzten {} aehnlichen Einheiten)", hist.len()));
                }
            } else {
                v.push_str(" Keine vergleichbare fruehere Einheit (Dauer +-20 %, Schlagzahl +-2, Drag +-10).");
            }
        }
        if let Some(p) = power {
            let prev_avg = if hist.is_empty() {
                None
            } else {
                let powers: Vec<f64> = hist.iter().filter_map(|h| h.1).collect();
                if powers.is_empty() { None } else { Some(powers.iter().sum::<f64>() / powers.len() as f64) }
            };
            v.push_str(&format!(" Leistung {} W.", de0(*p)));
            if let Some(pa) = prev_avg {
                let delta = p - pa;
                v.push_str(&format!(" ({} W zur mittleren Leistung der letzten {} aehnlichen Einheiten)", if delta >= 0.0 { format!("+{}", de0(delta)) } else { de0(delta) }, hist.len()));
            }
        }
        if let Some(d) = drag {
            v.push_str(&format!(" Drag-Faktor {}.", de0(*d)));
        }
        if let Some(st) = strokes {
            v.push_str(&format!(" {} Zuege.", st));
        }
        if let Some(r) = rate {
            v.push_str(&format!(" Schlagfrequenz {}/min.", de0(*r)));
        }
        if let Some(j) = joule_pro_schlag {
            v.push_str(&format!(" Arbeit pro Schlag {} J.", de0(j)));
        }
        if let Some(sd) = pace_sd {
            // Nur Beobachtung, keine Wertung (docs/sportwissen.md E7).
            v.push_str(&format!(" Pace-Streuung {} s/500 m ueber {} Schlaege.", de1(sd), paces.len()));
        }
        if let Some(hr) = a.avg_heart_rate {
            v.push_str(&format!(" Puls im Schnitt {}.", hr));
        }
        // Technikwerte nur aus PM5-Bluetooth, ohne Absolut-Zielbereiche (E2-E4).
        if let Some(l) = len_cm {
            v.push_str(&format!(" Zuglaenge {} cm.", de1(*l)));
        }
        if let Some(f) = force_n {
            let prev_force = if hist.is_empty() {
                None
            } else {
                let forces: Vec<f64> = hist.iter().filter_map(|h| h.2).collect();
                if forces.is_empty() { None } else { Some(forces.iter().sum::<f64>() / forces.len() as f64) }
            };
            v.push_str(&format!(" Spitzenkraft {} N.", de0(*f)));
            if let Some(pf) = prev_force {
                let delta = f - pf;
                v.push_str(&format!(" ({} N zur mittleren Spitzenkraft der letzten {} aehnlichen Einheiten)", if delta >= 0.0 { format!("+{}", de0(delta)) } else { de0(delta) }, hist.len()));
            }
        }
        if let Some(p) = pos_pct {
            v.push_str(&format!(" Peak-Position {} % des Zugs.", de1(*p)));
        }
    }
    Ok(("erg".to_string(), v, basis))
}

fn evaluate_default(ctx: &Ctx, sport: &str) -> Teil {
    let a = ctx.a;
    let basis = json!({
        "sport_type": sport,
        "duration_s": a.duration_s,
        "distance_m": a.distance_m,
        "calories_kcal": a.calories_kcal,
        "avg_hr": a.avg_heart_rate,
    });
    let mut kopf = format!(
        "{} ueber {} min{}.",
        sport,
        de0(a.duration_s / 60.0),
        a.distance_m.map(|d| format!(", {} km", de1(d / 1000.0))).unwrap_or_default()
    );
    if let Some(hr) = a.avg_heart_rate {
        kopf.push_str(&format!(" Puls im Schnitt {}.", hr));
    }
    ("default".to_string(), kopf, basis)
}

/// FIRST-Rahmen fuer Marathons: 3 Laeufe + 2 Cross-Einheiten pro Woche [FIRST].
/// Bewertet nur den Teil, zu dem die aktuelle Einheit gehoert.
fn regel_first_struktur(ctx: &Ctx, s: &Saisonziel, b: &mut Bewertung, basis: &mut Value) -> Result<(), sportpult_core::rusqlite::Error> {
    let sport = ctx.a.sport_type.as_str();
    let ist_lauf = sport == "running";
    let ist_cross = CROSS.contains(&sport);
    if !ist_lauf && !ist_cross {
        return Ok(());
    }
    let wochen = ctx.wochen_basis()?;
    let laeufe = ctx.anzahl(&["running"], 28)? as f64 / wochen;
    let cross = ctx.anzahl(&CROSS, 28)? as f64 / wochen;
    let label = ctx.saison_label(s);
    if ist_lauf {
        if laeufe + 0.05 >= FIRST_LAEUFE {
            b.gut(Bezug::Saisonziel, &label, format!("Im Schnitt {} Laeufe pro Woche, wie im FIRST-Rahmen (3 Laeufe pro Woche).", de1(laeufe)), Some("FIRST"));
        } else {
            b.besser(
                Bezug::Saisonziel,
                &label,
                format!("Im Schnitt {} Laeufe pro Woche. Das FIRST-Programm fuer Marathons plant 3 gezielte Laeufe pro Woche.", de1(laeufe)),
                Some("FIRST"),
            );
        }
    } else if cross + 0.05 >= FIRST_CROSS {
        b.gut(
            Bezug::Saisonziel,
            &label,
            format!("Zaehlt als Cross-Training: im Schnitt {} Rad- oder Erg-Einheiten pro Woche, FIRST plant 2.", de1(cross)),
            Some("FIRST"),
        );
    } else {
        b.gut(
            Bezug::Saisonziel,
            &label,
            format!("Zaehlt als Cross-Training zum Marathon (im Schnitt {} pro Woche, FIRST plant 2 neben 3 Laeufen).", de1(cross)),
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
fn regel_budget(ctx: &Ctx, s: &Saisonziel, b: &mut Bewertung, basis: &mut Value) -> Result<(), sportpult_core::rusqlite::Error> {
    let Some(budget) = &s.budget else { return Ok(()) };
    let wd = ctx.start.weekday().num_days_from_monday() as i64;
    let montag = (ctx.start - Duration::days(wd)).date_naive().and_hms_opt(0, 0, 0).unwrap().and_utc();
    let (sek, tage): (f64, i64) = ctx.conn.query_row(
        "SELECT COALESCE(SUM(duration_s), 0), COUNT(DISTINCT substr(start_time, 1, 10)) FROM activity
         WHERE start_time >= ?1 AND start_time < ?2",
        params![ts(montag), ctx.bis],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let stunden = sek / 3600.0;
    let mut zuviel = Vec::new();
    if let Some(max) = budget.hours_max {
        if stunden > max {
            zuviel.push(format!("{} h (Rahmen bis {} h)", de1(stunden), de1(max)));
        }
    }
    if let Some(d) = budget.days_per_week {
        if tage > d as i64 {
            zuviel.push(format!("{} Trainingstage (Rahmen {})", tage, d));
        }
    }
    if !zuviel.is_empty() {
        b.besser(
            Bezug::Saisonziel,
            "Dein Wochenrahmen",
            format!("Diese Woche schon {}. Fuer den Rest der Woche eher Pause oder locker.", zuviel.join(" und ")),
            None,
        );
    }
    if let Value::Object(m) = basis {
        m.insert("week_so_far".into(), json!({"hours": (stunden * 10.0).round() / 10.0, "days": tage}));
    }
    Ok(())
}
