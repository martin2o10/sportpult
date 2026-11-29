//! Insight-Engine: scannt Uebungen, legt Insights an, nimmt Feedback entgegen.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sportpult_core::rusqlite::{Connection, OptionalExtension, params};

use crate::catalog::{SuggestionCatalog, generic_suggestion};
use crate::stagnation::{DetectorConfig, detect_stagnation};

pub struct InsightEngine<'a> {
    conn: &'a Connection,
    pub detector: DetectorConfig,
}

#[derive(Debug, Default, Clone)]
pub struct InsightRunReport {
    pub scanned_exercises: usize,
    pub created: usize,
    pub skipped_duplicate: usize,
}

impl<'a> InsightEngine<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self {
            conn,
            detector: DetectorConfig::default(),
        }
    }

    /// Ein Lauf: alle Uebungen mit Kraftsaetzen pruefen, Insights anlegen.
    /// `catalog` kommt lokal aus dem Benutzerprofil, nicht aus dem Repo.
    pub fn run(
        &self,
        catalog: Option<&SuggestionCatalog>,
        now: DateTime<Utc>,
    ) -> Result<InsightRunReport, sportpult_core::rusqlite::Error> {
        let mut report = InsightRunReport::default();
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT exercise_id FROM strength_set WHERE exercise_id IS NOT NULL",
        )?;
        let ids: Vec<i64> = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;

        for exercise_id in ids {
            report.scanned_exercises += 1;
            if let Some(stag) = detect_stagnation(self.conn, exercise_id, &self.detector, now)? {
                // Duplikat vermeiden: kein pending-Insight desselben Typs fuer dieselbe Uebung
                let dup: Option<i64> = self
                    .conn
                    .query_row(
                        "SELECT id FROM insight WHERE type = 'stagnation' AND status = 'pending'
                         AND json_extract(snapshot, '$.exercise_id') = ?1 LIMIT 1",
                        params![exercise_id],
                        |r| r.get(0),
                    )
                    .optional()?;
                if dup.is_some() {
                    report.skipped_duplicate += 1;
                    continue;
                }

                let (name, muscle_groups) = self.conn.query_row(
                    "SELECT canonical_name, muscle_groups FROM exercise WHERE id = ?1",
                    params![exercise_id],
                    |r| {
                        let mg: String = r.get(1)?;
                        let groups: Vec<String> =
                            serde_json::from_str(&mg).unwrap_or_default();
                        Ok((r.get::<_, String>(0)?, groups))
                    },
                )?;

                let suggestion = catalog
                    .and_then(|c| c.find(&name, &muscle_groups))
                    .map(|e| format!("{} ({})", e.body, e.title))
                    .unwrap_or_else(|| generic_suggestion().to_string());

                let message = stag.message(&suggestion);
                let rule_id: Option<i64> = self
                    .conn
                    .query_row(
                        "SELECT id FROM guidelines WHERE enabled = 1
                         AND json_extract(condition_json, '$.type') = 'stagnation' LIMIT 1",
                        [],
                        |r| r.get(0),
                    )
                    .optional()?;

                self.conn.execute(
                    "INSERT INTO insight (type, snapshot, message, status, rule_id)
                     VALUES ('stagnation', ?1, ?2, 'pending', ?3)",
                    params![stag.snapshot().to_string(), message, rule_id],
                )?;
                report.created += 1;
            }
        }
        Ok(report)
    }

    /// Feedback: Insight annehmen.
    pub fn accept(&self, insight_id: i64) -> Result<bool, sportpult_core::rusqlite::Error> {
        self.decide(insight_id, "accepted")
    }

    /// Feedback: Insight verwerfen.
    pub fn dismiss(&self, insight_id: i64) -> Result<bool, sportpult_core::rusqlite::Error> {
        self.decide(insight_id, "dismissed")
    }

    fn decide(&self, insight_id: i64, status: &str) -> Result<bool, sportpult_core::rusqlite::Error> {
        let changed = self.conn.execute(
            "UPDATE insight SET status = ?1, decided_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
             WHERE id = ?2 AND status = 'pending'",
            params![status, insight_id],
        )?;
        Ok(changed > 0)
    }

    /// Offene Insights (z. B. fuer Digest oder Bot).
    pub fn pending(&self) -> Result<Vec<(i64, String, Value)>, sportpult_core::rusqlite::Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, message, snapshot FROM insight WHERE status = 'pending' ORDER BY created_at",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or(Value::Null),
                ))
            })?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }
}
