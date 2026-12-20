//! Wochen-Digest: lokal gerendert aus der SQLite-DB, deterministisch testbar.

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use sportpult_core::rusqlite::{Connection, OptionalExtension, params};
use sportpult_insights::InsightEngine;

#[derive(Debug, Clone, Serialize)]
pub struct WeeklyDigest {
    pub week_start: String,
    pub week_end: String,
    pub lines: Vec<String>,
}

impl WeeklyDigest {
    pub fn to_text(&self) -> String {
        let mut out = format!(
            "Sportpult Wochen-Digest {} bis {}\n",
            self.week_start, self.week_end
        );
        for line in &self.lines {
            out.push_str(line);
            out.push('\n');
        }
        out
    }
}

fn de1(x: f64) -> String {
    format!("{:.1}", x).replace('.', ",")
}

fn de0(x: f64) -> String {
    format!("{:.0}", x).replace('.', ",")
}

/// Rendert den Digest fuer die Woche, die `week_start` (Mo 00:00 UTC) beginnt.
pub fn render_week(
    conn: &Connection,
    week_start: DateTime<Utc>,
) -> Result<WeeklyDigest, sportpult_core::rusqlite::Error> {
    let week_end = week_start + Duration::days(7);
    let from = week_start.format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let to = week_end.format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let mut lines = Vec::new();

    // Aktivitaeten der Woche
    let (count, dist_m, kcal): (i64, Option<f64>, Option<f64>) = conn.query_row(
        "SELECT COUNT(*), SUM(distance_m), SUM(calories_kcal) FROM activity
         WHERE start_time >= ?1 AND start_time < ?2",
        params![from, to],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    lines.push(format!("Aktivitaeten: {}", count));
    if let Some(d) = dist_m {
        if d > 0.0 {
            lines.push(format!("Distanz gesamt: {} km", de1(d / 1000.0)));
        }
    }
    if let Some(k) = kcal {
        if k > 0.0 {
            lines.push(format!("Kalorien aktiv: {} kcal", de0(k)));
        }
    }
    let mut stmt = conn.prepare(
        "SELECT sport_type, COUNT(*), SUM(distance_m) FROM activity
         WHERE start_time >= ?1 AND start_time < ?2 GROUP BY sport_type ORDER BY COUNT(*) DESC",
    )?;
    let per_sport: Vec<(String, i64, Option<f64>)> = stmt
        .query_map(params![from.clone(), to.clone()], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?
        .collect::<Result<_, _>>()?;
    for (sport, n, d) in per_sport {
        let dist = d
            .filter(|x| *x > 0.0)
            .map(|x| format!(", {} km", de1(x / 1000.0)))
            .unwrap_or_default();
        lines.push(format!("  {}: {}x{}", sport, n, dist));
    }

    // Gesundheit der Woche
    let health: Option<(Option<f64>, Option<f64>, Option<f64>, Option<f64>)> = conn
        .query_row(
            "SELECT AVG(weight_g) / 1000.0, AVG(sleep_s) / 3600.0, AVG(hrv_rmss_ms), AVG(resting_hr)
             FROM daily_health WHERE date >= ?1 AND date < ?2",
            params![&from[..10], &to[..10]],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    if let Some((w, sleep, hrv, rhr)) = health {
        if w.is_some() || sleep.is_some() {
            lines.push("Gesundheit (Schnitt):".to_string());
            if let Some(w) = w {
                lines.push(format!("  Gewicht: {} kg", de1(w)));
            }
            if let Some(s) = sleep {
                lines.push(format!("  Schlaf: {} h", de1(s)));
            }
            if let Some(h) = hrv {
                lines.push(format!("  HRV: {} ms", de1(h)));
            }
            if let Some(r) = rhr {
                lines.push(format!("  Ruhe-HF: {} /min", de0(r)));
            }
        }
    }

    // Offene Insights
    let engine = InsightEngine::new(conn);
    let pending = engine.pending()?;
    lines.push(format!("Offene Insights: {}", pending.len()));
    for (id, msg, _snap) in &pending {
        lines.push(format!("  #{}: {}", id, msg));
    }

    // Einzel-Analysen der Woche konsolidiert (Issue #4 3.8): nur aktive
    // Versionen zaehlen, alte supersedierte Versionen nicht.
    let analyses: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM activity_analysis aa JOIN activity a ON a.id = aa.activity_id
             WHERE aa.superseded_by IS NULL AND a.start_time >= ?1 AND a.start_time < ?2",
            params![from, to],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(0);
    lines.push(format!("Analysen dieser Woche: {}", analyses));

    // Aktives Saisonziel (naechstes Datum, noch nicht vorbei) und Richtungen
    let saison: Option<(String, String)> = conn
        .query_row(
            "SELECT title, target_date FROM goals WHERE type = 'event' AND status = 'active'
             AND target_date IS NOT NULL AND substr(target_date, 1, 10) >= substr(?1, 1, 10)
             ORDER BY target_date LIMIT 1",
            params![to],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((title, date)) = saison {
        lines.push(format!("Saisonziel: {} am {}", title, date));
    }
    let mut stmt = conn.prepare(
        "SELECT title, metric, target_value FROM goals WHERE type = 'direction' AND status = 'active'",
    )?;
    let goals: Vec<(String, Option<String>, Option<f64>)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    if !goals.is_empty() {
        lines.push("Richtungsziele:".to_string());
        for (title, metric, target) in goals {
            let m = metric
                .map(|m| target.map(|t| format!(" ({}: {} {})", m, de1(t), "")).unwrap_or_default())
                .unwrap_or_default();
            lines.push(format!("  {}{}", title, m));
        }
    }

    Ok(WeeklyDigest {
        week_start: from,
        week_end: to,
        lines,
    })
}
