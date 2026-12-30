//! Ziele fuer die Analyse: ein zeitlich begrenztes Saisonziel (goals.type =
//! 'event', z. B. ein Marathon mit Datum und Zielzeit) und dauerhafte
//! Richtungsziele (goals.type = 'direction', z. B. Trailrunning).
//!
//! Persoenliche Ziele liegen nur in der lokalen DB, nie im Repo. Zusatzwerte
//! eines Saisonziels stehen als JSON in goals.config:
//! {"distance_m": 42195, "budget": {"days_per_week": 4, "hours_min": 6, "hours_max": 8}}

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sportpult_core::rusqlite::{Connection, params};

/// Zeitrahmen pro Woche, den sich der Nutzer selbst setzt.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Budget {
    pub days_per_week: Option<u32>,
    pub hours_min: Option<f64>,
    pub hours_max: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Saisonziel {
    pub id: i64,
    pub title: String,
    pub sport_type: Option<String>,
    pub target_date: NaiveDate,
    pub distance_m: Option<f64>,
    pub target_time_s: Option<f64>,
    pub budget: Option<Budget>,
}

impl Saisonziel {
    /// Zielpace in s/km aus Zielzeit und Strecke.
    pub fn zielpace_s_per_km(&self) -> Option<f64> {
        match (self.target_time_s, self.distance_m) {
            (Some(t), Some(d)) if d > 0.0 && t > 0.0 => Some(t / (d / 1000.0)),
            _ => None,
        }
    }

    /// Volle Wochen vom Bezugszeitpunkt bis zum Zieldatum.
    pub fn wochen_bis(&self, bezug: DateTime<Utc>) -> i64 {
        (self.target_date - bezug.date_naive()).num_days().max(0) / 7
    }

    /// Gilt das Saisonziel fuer diese Sportart als Hauptsportart?
    pub fn ist_sportart(&self, sport: &str) -> bool {
        self.sport_type.as_deref() == Some(sport)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Richtung {
    pub id: i64,
    pub title: String,
    pub sport_type: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Ziele {
    /// Naechstes aktives Saisonziel, dessen Datum noch nicht vorbei ist.
    pub saison: Option<Saisonziel>,
    /// Dauerhafte Richtungen (bleiben auch nach dem Saisonziel bestehen).
    pub richtungen: Vec<Richtung>,
}

impl Ziele {
    pub fn richtungen_fuer(&self, sport: &str) -> Vec<&Richtung> {
        self.richtungen
            .iter()
            .filter(|r| r.sport_type.as_deref().map(|s| s == sport).unwrap_or(true))
            .collect()
    }
}

/// Wochenstunden aus dem Trainingsprofil (app_meta "training_profile"), wenn
/// das Ziel selbst keinen Rahmen nennt.
fn budget_aus_profil(conn: &Connection) -> Option<Budget> {
    let json: String = conn
        .query_row("SELECT value FROM app_meta WHERE key = 'training_profile'", [], |r| r.get(0))
        .ok()?;
    let v: Value = serde_json::from_str(&json).ok()?;
    let b = Budget {
        days_per_week: None,
        hours_min: v["stunden_von"].as_f64(),
        hours_max: v["stunden_bis"].as_f64().or(v["stunden_von"].as_f64()),
    };
    (b != Budget::default()).then_some(b)
}

fn parse_date(s: &str) -> Option<NaiveDate> {
    s.get(0..10).and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
}

/// Liest die aktiven Ziele zum Bezugszeitpunkt (Start der Aktivitaet).
pub fn load(conn: &Connection, bezug: DateTime<Utc>) -> Ziele {
    let mut ziele = Ziele::default();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT id, title, sport_type FROM goals WHERE type = 'direction' AND status = 'active' ORDER BY id",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok(Richtung {
                id: r.get(0)?,
                title: r.get(1)?,
                sport_type: r.get(2)?,
            })
        }) {
            ziele.richtungen = rows.filter_map(Result::ok).collect();
        }
    }
    if let Ok(mut stmt) = conn.prepare(
        "SELECT id, title, sport_type, target_date, metric, target_value, config FROM goals
         WHERE type = 'event' AND status = 'active' AND target_date IS NOT NULL ORDER BY target_date, id",
    ) {
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, Option<f64>>(5)?,
                r.get::<_, Option<String>>(6)?,
            ))
        });
        if let Ok(rows) = rows {
            for (id, title, sport_type, date, metric, value, config) in rows.filter_map(Result::ok) {
                let Some(target_date) = parse_date(&date) else { continue };
                if target_date < bezug.date_naive() {
                    continue;
                }
                let cfg: Value = config
                    .and_then(|c| serde_json::from_str(&c).ok())
                    .unwrap_or(Value::Null);
                let budget = cfg
                    .get("budget")
                    .and_then(|b| serde_json::from_value::<Budget>(b.clone()).ok())
                    .or_else(|| budget_aus_profil(conn));
                ziele.saison = Some(Saisonziel {
                    id,
                    title,
                    sport_type,
                    target_date,
                    distance_m: cfg.get("distance_m").and_then(Value::as_f64),
                    target_time_s: if metric.as_deref() == Some("time_s") { value } else { None },
                    budget,
                });
                break;
            }
        }
    }
    ziele
}

/// Eingabe aus der UI zum Anlegen oder Aendern eines Ziels.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ZielEingabe {
    pub id: Option<i64>,
    /// 'direction' (dauerhafte Richtung) oder 'event' (Saisonziel mit Datum)
    pub kind: String,
    pub title: String,
    pub sport_type: Option<String>,
    /// YYYY-MM-DD, nur fuer 'event'
    pub target_date: Option<String>,
    pub target_time_s: Option<f64>,
    pub distance_m: Option<f64>,
    pub budget: Option<Budget>,
}

#[derive(Debug, thiserror::Error)]
pub enum ZielFehler {
    #[error("{0}")]
    Eingabe(String),
    #[error("SQLite: {0}")]
    Sqlite(#[from] sportpult_core::rusqlite::Error),
}

/// Legt ein Ziel an oder aktualisiert es. Liefert die ID.
pub fn save(conn: &Connection, z: &ZielEingabe) -> Result<i64, ZielFehler> {
    let title = z.title.trim();
    if title.is_empty() {
        return Err(ZielFehler::Eingabe("Titel fehlt".into()));
    }
    if z.kind != "direction" && z.kind != "event" {
        return Err(ZielFehler::Eingabe("Art muss 'direction' oder 'event' sein".into()));
    }
    let date = if z.kind == "event" {
        let d = z
            .target_date
            .as_deref()
            .and_then(parse_date)
            .ok_or_else(|| ZielFehler::Eingabe("Saisonziel braucht ein Datum (JJJJ-MM-TT)".into()))?;
        Some(d.format("%Y-%m-%d").to_string())
    } else {
        None
    };
    let sport = z.sport_type.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let mut cfg = serde_json::Map::new();
    if let Some(d) = z.distance_m.filter(|d| *d > 0.0) {
        cfg.insert("distance_m".into(), json!(d));
    }
    if let Some(b) = &z.budget {
        if *b != Budget::default() {
            cfg.insert("budget".into(), serde_json::to_value(b).unwrap_or(Value::Null));
        }
    }
    let config = if cfg.is_empty() { None } else { Some(Value::Object(cfg).to_string()) };
    let (metric, value) = match z.target_time_s.filter(|t| *t > 0.0) {
        Some(t) => (Some("time_s"), Some(t)),
        None => (None, None),
    };
    match z.id {
        Some(id) => {
            conn.execute(
                "UPDATE goals SET type = ?2, title = ?3, sport_type = ?4, target_date = ?5, metric = ?6,
                        target_value = ?7, config = ?8, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                 WHERE id = ?1",
                params![id, z.kind, title, sport, date, metric, value, config],
            )?;
            Ok(id)
        }
        None => Ok(conn.query_row(
            "INSERT INTO goals (type, title, sport_type, target_date, metric, target_value, config)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) RETURNING id",
            params![z.kind, title, sport, date, metric, value, config],
            |r| r.get(0),
        )?),
    }
}

/// Status setzen: 'active', 'reached' oder 'abandoned'.
pub fn set_status(conn: &Connection, id: i64, status: &str) -> Result<bool, ZielFehler> {
    if !matches!(status, "active" | "reached" | "abandoned") {
        return Err(ZielFehler::Eingabe("Status unbekannt".into()));
    }
    let n = conn.execute(
        "UPDATE goals SET status = ?2, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ?1",
        params![id, status],
    )?;
    Ok(n > 0)
}

/// Entfernt ein Ziel samt hinterlegter Strecke. Aktivitaeten bleiben.
pub fn loeschen(conn: &Connection, id: i64) -> Result<(), ZielFehler> {
    conn.execute("DELETE FROM goals WHERE id = ?1", [id])?;
    Ok(())
}

/// Alle Ziele fuer die UI.
pub fn list(conn: &Connection) -> Result<Vec<Value>, ZielFehler> {
    let mut stmt = conn.prepare(
        "SELECT id, type, title, sport_type, target_date, metric, target_value, config, status
         FROM goals ORDER BY status = 'active' DESC, type DESC, target_date, id",
    )?;
    let rows = stmt
        .query_map([], |r| {
            let config: Option<String> = r.get(7)?;
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "kind": r.get::<_, String>(1)?,
                "title": r.get::<_, String>(2)?,
                "sport_type": r.get::<_, Option<String>>(3)?,
                "target_date": r.get::<_, Option<String>>(4)?,
                "target_time_s": if r.get::<_, Option<String>>(5)?.as_deref() == Some("time_s") { r.get::<_, Option<f64>>(6)? } else { None },
                "config": config.and_then(|c| serde_json::from_str::<Value>(&c).ok()),
                "status": r.get::<_, String>(8)?,
            }))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}
