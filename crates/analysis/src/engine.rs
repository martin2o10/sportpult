//! Analyse-Engine: erzeugt pro neuer Aktivitaet eine Analyse-Zeile in
//! activity_analysis. Aeltere Analysen derselben Aktivitaet werden ueber
//! superseded_by verkettet. Push-Budget pro Tag (Default 5) verhindert
//! eine Flut an Telegram-Nachrichten.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::json;
use sportpult_core::rusqlite::{Connection, params};

use crate::evaluators::{evaluate, load_activity, Verdict};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PushBudget {
    pub used: u32,
    pub limit: u32,
}

impl PushBudget {
    pub fn remaining(&self) -> u32 {
        self.limit.saturating_sub(self.used)
    }
    pub fn allow(&self) -> bool {
        self.used < self.limit
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AnalysisResult {
    pub activity_id: i64,
    pub kind: String,
    pub verdict: String,
    pub basis: serde_json::Value,
    pub suggestions: Option<String>,
    pub analysis_id: i64,
    pub pushed: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AnalysisRunReport {
    pub results: Vec<AnalysisResult>,
    pub skipped: Vec<i64>,
    /// Analysen, die wegen des Tages-Push-Limits nicht einzeln gepusht wurden
    /// (Laermschutz, Issue #4 3.6): werden als eine Sammel-Meldung versendet.
    pub overflow: usize,
}

pub struct AnalysisEngine<'a> {
    conn: &'a Connection,
    /// Tages-Push-Limit, 0 = unbegrenzt (nur Tests)
    push_limit: u32,
}

impl<'a> AnalysisEngine<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn, push_limit: 5 }
    }

    pub fn with_push_limit(conn: &'a Connection, limit: u32) -> Self {
        Self { conn, push_limit: limit }
    }

    /// Push-Budget fuer heute aus app_meta lesen.
    pub fn push_budget(&self, now: DateTime<Utc>) -> Result<PushBudget, sportpult_core::rusqlite::Error> {
        let limit = if self.push_limit == 0 {
            u32::MAX
        } else {
            self.push_limit
        };
        let key = format!("analysis_pushes_{}", now.format("%Y-%m-%d"));
        let used: Option<i64> = self
            .conn
            .query_row(
                "SELECT CAST(value AS INTEGER) FROM app_meta WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .ok()
            .flatten();
        Ok(PushBudget {
            used: used.unwrap_or(0).max(0) as u32,
            limit,
        })
    }

    fn bump_push_budget(&self, now: DateTime<Utc>) -> Result<(), sportpult_core::rusqlite::Error> {
        let key = format!("analysis_pushes_{}", now.format("%Y-%m-%d"));
        self.conn.execute(
            "INSERT INTO app_meta (key, value) VALUES (?1, '1')
             ON CONFLICT(key) DO UPDATE SET value = CAST(value AS INTEGER) + 1",
            params![key],
        )?;
        Ok(())
    }

    /// Analysiert eine einzelne Aktivitaet und legt die Analyse-Zeile an.
    /// Eine vorhandene aktive Analyse derselben Aktivitaet wird supersediert.
    pub fn analyze(&self, activity_id: i64, now: DateTime<Utc>) -> Result<Option<AnalysisResult>, AnalysisError> {
        self.bewerten(activity_id, now, true)
    }

    /// Wie `analyze`, aber ohne Benachrichtigung: fuer Altbestand und fuer
    /// Aktivitaeten, die der Nutzer in der Quelle nachtraeglich geaendert hat.
    pub fn analyze_still(&self, ids: &[i64], now: DateTime<Utc>) -> Result<usize, AnalysisError> {
        let mut n = 0;
        for id in ids {
            n += self.bewerten(*id, now, false)?.is_some() as usize;
        }
        Ok(n)
    }

    fn bewerten(&self, activity_id: i64, now: DateTime<Utc>, melden: bool) -> Result<Option<AnalysisResult>, AnalysisError> {
        let Some(a) = load_activity(self.conn, activity_id)? else {
            return Ok(None);
        };
        let verdict: Verdict = evaluate(self.conn, &a, now)?;
        // Erst einfuegen (RETURNING wegen FK auf superseded_by), dann Vorgaenger verketten
        let analysis_id: i64 = self.conn.query_row(
            "INSERT INTO activity_analysis (activity_id, kind, verdict, basis, suggestions, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             RETURNING id",
            params![
                activity_id,
                verdict.kind,
                verdict.verdict,
                serde_json::to_string(&verdict.basis).unwrap_or_else(|_| "{}".to_string()),
                verdict.suggestions,
                now.to_rfc3339(),
            ],
            |r| r.get(0),
        )?;
        self.conn.execute(
            "UPDATE activity_analysis SET superseded_by = ?1 WHERE activity_id = ?2 AND id != ?1 AND superseded_by IS NULL",
            params![analysis_id, activity_id],
        )?;
        let budget = self.push_budget(now)?;
        let pushed = melden && budget.allow();
        if pushed {
            self.bump_push_budget(now)?;
        }
        Ok(Some(AnalysisResult {
            activity_id,
            kind: verdict.kind,
            verdict: verdict.verdict,
            basis: verdict.basis,
            suggestions: verdict.suggestions,
            analysis_id,
            pushed,
        }))
    }

    /// Analysiert alle neuen Aktivitaeten eines Sync-Laufs. Aktivitaeten, die
    /// durch eine Vereinigung geloescht wurden, sind nicht mehr in new_ids.
    pub fn analyze_new(&self, new_ids: &[i64], now: DateTime<Utc>) -> Result<AnalysisRunReport, AnalysisError> {
        let mut report = AnalysisRunReport::default();
        for id in new_ids {
            // Pruefen, ob die Aktivitaet noch existiert (Merge kann sie entfernt haben)
            let exists: Option<i64> = self
                .conn
                .query_row("SELECT id FROM activity WHERE id = ?1", params![id], |r| r.get(0))
                .ok()
                .flatten();
            match exists {
                Some(_) => match self.analyze(*id, now)? {
                    Some(res) => {
                        if !res.pushed {
                            report.overflow += 1;
                        }
                        report.results.push(res);
                    }
                    None => report.skipped.push(*id),
                },
                None => report.skipped.push(*id),
            }
        }
        Ok(report)
    }

    /// Alte Analysen aufraeumen: nur die neueste Version pro Aktivitaet bleibt
    /// ohne superseded_by; aeltere Versionen behalten ihre Verweise.
    #[allow(dead_code)]
    pub fn active_analysis_for(&self, activity_id: i64) -> Result<Option<AnalysisResult>, AnalysisError> {
        let row = self
            .conn
            .query_row(
                "SELECT id, kind, verdict, basis, suggestions FROM activity_analysis WHERE activity_id = ?1 AND superseded_by IS NULL ORDER BY id DESC LIMIT 1",
                params![activity_id],
                |r| {
                    Ok(AnalysisResult {
                        activity_id,
                        analysis_id: r.get(0)?,
                        kind: r.get(1)?,
                        verdict: r.get(2)?,
                        basis: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or(json!({})),
                        suggestions: r.get(4)?,
                        pushed: false,
                    })
                },
            )
            .ok();
        Ok(row)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum AnalysisError {
    #[error("SQLite: {0}")]
    Sqlite(#[from] sportpult_core::rusqlite::Error),
    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),
}
