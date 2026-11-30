//! Regelbasierte Antworten aus der lokalen Datenbank. Ohne KI voll funktionsfaehig.

use chrono::{DateTime, Datelike, Duration, Utc};
use sportpult_core::rusqlite::{Connection, OptionalExtension, params};
use sportpult_insights::InsightEngine;

fn de1(x: f64) -> String {
    format!("{:.1}", x).replace('.', ",")
}

/// Regelbasierte Antwort auf eine Nutzereingabe.
pub fn rule_based_answer(conn: &Connection, input: &str, now: DateTime<Utc>) -> String {
    let q = input.trim().to_lowercase();
    let monday = now.date_naive()
        - Duration::days(now.weekday().num_days_from_monday() as i64);
    let week_from = monday.and_hms_opt(0, 0, 0).unwrap().and_utc();
    let from = week_from.format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let to = now.format("%Y-%m-%dT%H:%M:%SZ").to_string();

    if q.contains("km") || q.contains("kilometer") || q.contains("distanz") || q.contains("gelaufen") {
        let (n, d): (i64, Option<f64>) = conn
            .query_row(
                "SELECT COUNT(*), SUM(distance_m) FROM activity WHERE start_time >= ?1 AND start_time < ?2",
                params![from, to],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap_or((0, None));
        let km = d.unwrap_or(0.0) / 1000.0;
        return format!(
            "Diese Woche: {} Aktivitaeten, {} km gesamt.",
            n,
            de1(km)
        );
    }
    if q.contains("gewicht") {
        let w: Option<i64> = conn
            .query_row(
                "SELECT weight_g FROM daily_health WHERE weight_g IS NOT NULL ORDER BY date DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
        return match w {
            Some(g) => format!("Letztes Gewicht: {} kg.", de1(g as f64 / 1000.0)),
            None => "Kein Gewicht in daily_health vorhanden.".to_string(),
        };
    }
    if q.contains("schlaf") {
        let s: Option<f64> = conn
            .query_row(
                "SELECT AVG(sleep_s) FROM daily_health WHERE sleep_s IS NOT NULL AND date >= ?1",
                params![(now - Duration::days(7)).format("%Y-%m-%d").to_string()],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
        return match s {
            Some(v) => format!("Schlaf im Schnitt der letzten 7 Tage: {} h.", de1(v / 3600.0)),
            None => "Keine Schlafdaten in den letzten 7 Tagen.".to_string(),
        };
    }
    if q.contains("hrv") {
        let h: Option<f64> = conn
            .query_row(
                "SELECT AVG(hrv_rmss_ms) FROM daily_health WHERE hrv_rmss_ms IS NOT NULL AND date >= ?1",
                params![(now - Duration::days(7)).format("%Y-%m-%d").to_string()],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
        return match h {
            Some(v) => format!("HRV im Schnitt der letzten 7 Tage: {} ms.", de1(v)),
            None => "Keine HRV-Daten in den letzten 7 Tagen.".to_string(),
        };
    }
    if q.contains("insight") {
        let engine = InsightEngine::new(conn);
        let pending = engine.pending().unwrap_or_default();
        if pending.is_empty() {
            return "Keine offenen Insights.".to_string();
        }
        let mut out = format!("{} offene Insights:", pending.len());
        for (id, msg, _) in pending.iter().take(3) {
            out.push_str(&format!("\n  #{}: {}", id, msg));
        }
        return out;
    }
    if q.contains("ziel") {
        // keine unwrap(): bei DB-Fehler saubere Meldung (Review P11c)
        let titles = conn
            .prepare("SELECT title FROM goals WHERE status = 'active'")
            .and_then(|mut stmt| {
                let rows = stmt.query_map([], |r| r.get(0))?;
                Ok(rows.collect::<Result<Vec<String>, _>>()?)
            });
        return match titles {
            Ok(t) if t.is_empty() => "Keine aktiven Ziele.".to_string(),
            Ok(t) => format!("Aktive Ziele: {}", t.join(", ")),
            Err(_) => "Ziele konnten nicht gelesen werden (Datenbankfehler).".to_string(),
        };
    }
    format!(
        "Verstanden. Regelbasierte Befehle: km diese woche, gewicht, schlaf, hrv, insights, ziele. (KI-Chat optional mit eigenem Mistral-Key.)"
    )
}
