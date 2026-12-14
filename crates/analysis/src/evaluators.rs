//! Evaluatoren je Sportart. Jede Bewertung enthaelt die Zahlenbasis (basis),
//! nie erfundene Werte. Wenig Daten -> kurze Einordnung.

use chrono::{DateTime, Duration, Utc};
use serde_json::{Value, json};
use sportpult_core::rusqlite::{Connection, OptionalExtension, params};

#[derive(Debug, Clone)]
pub struct Verdict {
    pub kind: String,
    pub verdict: String,
    pub basis: Value,
    pub suggestions: Option<String>,
}

fn de1(x: f64) -> String {
    format!("{:.1}", x).replace('.', ",")
}

fn de0(x: f64) -> String {
    format!("{:.0}", x).replace('.', ",")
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

/// Waehlt den Evaluator nach Sportart und liefert die Bewertung.
pub fn evaluate(conn: &Connection, a: &ActivityRow, now: DateTime<Utc>) -> Result<Verdict, sportpult_core::rusqlite::Error> {
    match a.sport_type.as_str() {
        "running" => evaluate_run(conn, a, now),
        "strength" => evaluate_strength(conn, a, now),
        "rowing" => evaluate_erg(conn, a, now),
        other => Ok(evaluate_default(a, other)),
    }
}

fn ziel_hinweis(conn: &Connection, sport: &str) -> String {
    let goals: Vec<String> = conn
        .prepare("SELECT title FROM goals WHERE type = 'direction' AND status = 'active' AND (sport_type = ?1 OR sport_type IS NULL)")
        .and_then(|mut s| {
            Ok(s.query_map(params![sport], |r| r.get(0))?
                .collect::<Result<Vec<String>, _>>()?)
        })
        .unwrap_or_default();
    if goals.is_empty() {
        String::new()
    } else {
        format!(" Zielbezug: {}.", goals.join(", "))
    }
}

fn evaluate_run(conn: &Connection, a: &ActivityRow, now: DateTime<Utc>) -> Result<Verdict, sportpult_core::rusqlite::Error> {
    let from = (now - Duration::weeks(6)).format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let to = now.format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let (count, total_m, longest_m): (i64, f64, f64) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(distance_m), 0), COALESCE(MAX(distance_m), 0) FROM activity
         WHERE sport_type = 'running' AND start_time >= ?1 AND start_time < ?2 AND distance_m IS NOT NULL",
        params![from, to],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let km = a.distance_m.unwrap_or(0.0) / 1000.0;
    let pace = if km > 0.0 { a.duration_s / 1000.0 / km } else { 0.0 };
    let is_longest = a.distance_m.map(|d| d >= longest_m).unwrap_or(false);
    let basis = json!({
        "distance_km": de1(km),
        "duration_s": a.duration_s,
        "pace_min_per_km": de1(pace),
        "elevation_m": a.elevation_gain_m,
        "avg_hr": a.avg_heart_rate,
        "runs_last_6_weeks": count,
        "total_km_last_6_weeks": de1(total_m / 1000.0),
        "longest_km_last_6_weeks": de1(longest_m / 1000.0),
    });
    let mut v = format!(
        "Lauf ueber {} km in {} min (Schnitt {} min/km), {} Hoehenmeter. In den letzten 6 Wochen {} Laeufe mit {} km gesamt.",
        de1(km),
        de0(a.duration_s / 60.0),
        de1(pace),
        de0(a.elevation_gain_m.unwrap_or(0.0)),
        count,
        de1(total_m / 1000.0)
    );
    if is_longest && count > 1 {
        v.push_str(" Laengster Lauf der letzten 6 Wochen.");
    }
    v.push_str(&ziel_hinweis(conn, "running"));
    Ok(Verdict {
        kind: "run".to_string(),
        verdict: v,
        basis,
        suggestions: None,
    })
}

fn evaluate_strength(conn: &Connection, a: &ActivityRow, now: DateTime<Utc>) -> Result<Verdict, sportpult_core::rusqlite::Error> {
    // Volumen je Uebung dieser Einheit
    let mut stmt = conn.prepare(
        "SELECT e.canonical_name, SUM(s.reps * s.weight_kg), MAX(s.weight_kg), MAX(s.performed_at)
         FROM strength_set s LEFT JOIN exercise e ON e.id = s.exercise_id
         WHERE s.activity_id = ?1 GROUP BY s.exercise_id",
    )?;
    let rows: Vec<(String, f64, f64, String)> = stmt
        .query_map(params![a.id], |r| {
            Ok((
                r.get::<_, Option<String>>(0)?.unwrap_or_else(|| "unbekannt".to_string()),
                r.get::<_, Option<f64>>(1)?.unwrap_or(0.0),
                r.get::<_, Option<f64>>(2)?.unwrap_or(0.0),
                r.get(3)?,
            ))
        })?
        .collect::<Result<_, _>>()?;
    let total_volume: f64 = rows.iter().map(|r| r.1).sum();
    // Abstand zur letzten Kraft-Einheit
    let last_strength: Option<String> = conn
        .query_row(
            "SELECT MAX(start_time) FROM activity WHERE sport_type = 'strength' AND id != ?1 AND start_time < ?2",
            params![a.id, a.start_time],
            |r| r.get(0),
        )
        .optional()?;
    let days_since = last_strength
        .and_then(|s| DateTime::parse_from_rfc3339(&s).ok())
        .map(|t| (now - t.with_timezone(&Utc)).num_days())
        .unwrap_or(-1);
    let basis = json!({
        "exercises": rows.iter().map(|r| json!({"name": r.0, "volume_kg": de1(r.1), "top_weight_kg": de1(r.2)})).collect::<Vec<_>>(),
        "total_volume_kg": de1(total_volume),
        "days_since_last_strength": days_since,
        "duration_s": a.duration_s,
    });
    let mut v = format!(
        "Kraft-Einheit mit {} Uebungen, Gesamtvolumen {} kg.",
        rows.len(),
        de1(total_volume)
    );
    if days_since >= 0 {
        v.push_str(&format!(" Letzte Kraft-Einheit vor {} Tagen.", days_since));
    }
    v.push_str(&ziel_hinweis(conn, "strength"));
    Ok(Verdict {
        kind: "strength".to_string(),
        verdict: v,
        basis,
        suggestions: None,
    })
}

fn evaluate_erg(conn: &Connection, a: &ActivityRow, _now: DateTime<Utc>) -> Result<Verdict, sportpult_core::rusqlite::Error> {
    let erg: Option<(Option<f64>, Option<f64>, Option<f64>, Option<i64>, Option<f64>)> = conn
        .query_row(
            "SELECT split_500m_s, avg_power_w, drag_factor, stroke_count, stroke_rate_avg FROM erg_detail WHERE activity_id = ?1",
            params![a.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()?;
    // Historie: letzte 4 Erg-Einheiten vor dieser
    let mut stmt = conn.prepare(
        "SELECT e.split_500m_s, e.avg_power_w FROM erg_detail e JOIN activity ac ON ac.id = e.activity_id
         WHERE ac.sport_type = 'rowing' AND ac.start_time < ?1 AND e.split_500m_s IS NOT NULL
         ORDER BY ac.start_time DESC LIMIT 4",
    )?;
    let hist: Vec<(f64, Option<f64>)> = stmt
        .query_map(params![a.start_time], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let dist_km = a.distance_m.unwrap_or(0.0) / 1000.0;
    let basis = json!({
        "distance_km": de1(dist_km),
        "duration_s": a.duration_s,
        "split_500m_s": erg.as_ref().and_then(|e| e.0),
        "avg_power_w": erg.as_ref().and_then(|e| e.1),
        "drag_factor": erg.as_ref().and_then(|e| e.2),
        "stroke_count": erg.as_ref().and_then(|e| e.3),
        "previous_splits_500m_s": hist.iter().map(|h| h.0).collect::<Vec<_>>(),
    });
    let mut v = format!("Erg ueber {} km in {} min.", de1(dist_km), de0(a.duration_s / 60.0));
    if let Some((split, power, drag, strokes, _rate)) = &erg {
        if let Some(s) = split {
            v.push_str(&format!(" 500-m-Split {} s.", de1(*s)));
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
                v.push_str(&format!(" ({} W zur mittleren Leistung der letzten {} Einheiten)", if delta >= 0.0 { format!("+{}", de0(delta)) } else { de0(delta) }, hist.len()));
            }
        }
        if let Some(d) = drag {
            v.push_str(&format!(" Drag-Faktor {}.", de0(*d)));
        }
        if let Some(st) = strokes {
            v.push_str(&format!(" {} Zuege.", st));
        }
    }
    v.push_str(&ziel_hinweis(conn, "rowing"));
    Ok(Verdict {
        kind: "erg".to_string(),
        verdict: v,
        basis,
        suggestions: None,
    })
}

fn evaluate_default(a: &ActivityRow, sport: &str) -> Verdict {
    let basis = json!({
        "sport_type": sport,
        "duration_s": a.duration_s,
        "distance_m": a.distance_m,
        "calories_kcal": a.calories_kcal,
    });
    Verdict {
        kind: "default".to_string(),
        verdict: format!(
            "{} ueber {} min{}.",
            sport,
            de0(a.duration_s / 60.0),
            a.distance_m.map(|d| format!(", {} km", de1(d / 1000.0))).unwrap_or_default()
        ),
        basis,
        suggestions: None,
    }
}
