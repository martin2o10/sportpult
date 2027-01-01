//! Stagnations-Detektor mit Trendfenster. Deterministisch: `now` ist Parameter.

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use sportpult_core::rusqlite::{Connection, params};

#[derive(Debug, Clone)]
pub struct DetectorConfig {
    /// Trendfenster in Wochen.
    pub window_weeks: i64,
    /// Vergleich: letzte vs. vorherige Haelfte des Fensters (je 4 Wochen bei 8).
    pub recent_weeks: i64,
    /// Mindestanzahl Trainingseinheiten im Fenster.
    pub min_sessions: i64,
    /// Verbesserung darunter gilt als Stagnation (in Prozent).
    pub min_improvement_pct: f64,
}

impl Default for DetectorConfig {
    fn default() -> Self {
        Self {
            window_weeks: 8,
            recent_weeks: 4,
            min_sessions: 4,
            min_improvement_pct: 0.5,
        }
    }
}

/// Ergebnis der Stagnationspruefung inklusive kompletter Zahlenbasis.
#[derive(Debug, Clone, Serialize)]
pub struct Stagnation {
    pub exercise_id: i64,
    pub exercise_name: String,
    pub sessions: i64,
    pub window_from: String,
    pub window_to: String,
    pub best_before_kg: f64,
    pub best_recent_kg: f64,
    pub improvement_pct: f64,
    pub last_weight_kg: f64,
}

impl Stagnation {
    pub fn snapshot(&self) -> Value {
        json!({
            "exercise_id": self.exercise_id,
            "exercise": self.exercise_name,
            "sessions": self.sessions,
            "window_from": self.window_from,
            "window_to": self.window_to,
            "best_before_kg": self.best_before_kg,
            "best_recent_kg": self.best_recent_kg,
            "improvement_pct": self.improvement_pct,
            "last_weight_kg": self.last_weight_kg,
        })
    }

    pub fn message(&self, suggestion: &str) -> String {
        fn de(x: f64) -> String {
            format!("{:.1}", x).replace('.', ",")
        }
        format!(
            "Stagnation bei {name}: bestes Gewicht in den letzten 4 Wochen {recent} kg, in den 4 Wochen davor {before} kg ({pct} %), {sessions} Einheiten im Fenster {from} bis {to}. Letztes Gewicht {last} kg. Vorschlag: {sugg}",
            name = self.exercise_name,
            recent = de(self.best_recent_kg),
            before = de(self.best_before_kg),
            pct = format!("{:+.1}", self.improvement_pct).replace('.', ","),
            sessions = self.sessions,
            from = self.window_from,
            to = self.window_to,
            last = de(self.last_weight_kg),
            sugg = suggestion,
        )
    }
}

/// Prueft eine Uebung auf Stagnation. Pro Trainingstag zaehlt das beste Gewicht.
pub fn detect_stagnation(
    conn: &Connection,
    exercise_id: i64,
    cfg: &DetectorConfig,
    now: DateTime<Utc>,
) -> Result<Option<Stagnation>, sportpult_core::rusqlite::Error> {
    let window_from = now - Duration::weeks(cfg.window_weeks);
    let recent_from = now - Duration::weeks(cfg.recent_weeks);
    let iso = |t: DateTime<Utc>| t.format("%Y-%m-%dT%H:%M:%SZ").to_string();

    // Tag -> bestes Gewicht im Fenster
    let mut stmt = conn.prepare(
        "SELECT substr(performed_at, 1, 10) AS tag, MAX(weight_kg) AS best
         FROM strength_set
         WHERE exercise_id = ?1 AND weight_kg IS NOT NULL AND fraglich = 0
           AND performed_at >= ?2 AND performed_at < ?3
         GROUP BY tag
         ORDER BY tag",
    )?;
    let days: Vec<(String, f64)> = stmt
        .query_map(
            params![exercise_id, iso(window_from), iso(now)],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?)),
        )?
        .collect::<Result<_, _>>()?;

    let sessions = days.len() as i64;
    if sessions < cfg.min_sessions {
        return Ok(None);
    }

    let recent_cutoff = iso(recent_from)[..10].to_string();
    let best_recent = days
        .iter()
        .filter(|(tag, _)| *tag >= recent_cutoff)
        .map(|(_, w)| *w)
        .fold(0.0_f64, f64::max);
    let best_before = days
        .iter()
        .filter(|(tag, _)| *tag < recent_cutoff)
        .map(|(_, w)| *w)
        .fold(0.0_f64, f64::max);
    let last_weight = days.last().map(|(_, w)| *w).unwrap_or(0.0);

    let improvement_pct = if best_before > 0.0 {
        (best_recent - best_before) / best_before * 100.0
    } else {
        0.0
    };

    if improvement_pct >= cfg.min_improvement_pct {
        return Ok(None);
    }

    let name: String = conn.query_row(
        "SELECT canonical_name FROM exercise WHERE id = ?1",
        params![exercise_id],
        |r| r.get(0),
    )?;

    Ok(Some(Stagnation {
        exercise_id,
        exercise_name: name,
        sessions,
        window_from: iso(window_from),
        window_to: iso(now),
        best_before_kg: best_before,
        best_recent_kg: best_recent,
        improvement_pct,
        last_weight_kg: last_weight,
    }))
}
