//! Regressionstest aus dem Review (P3): Garmin g1 07:00:00Z 3600 s 10000 m mit
//! 3 Kraftsaetzen; Strava s1 07:00:30Z 3500 s 9800 m. Ablauf: sync garmin,
//! sync strava, merge, sync strava, sync garmin. Erwartet: 1 Aktivitaet,
//! Master garmin, 10000 m, 3600 s, 3 Kraftsaetze.

use chrono::{TimeZone, Utc};
use sportpult_core::{db, hash::sha256_hex};
use sportpult_sync::{
    ActivityRef, Connector, Detail, MergeEngine, NewActivity, StrengthSetData, SyncEngine,
    SyncError, SyncOptions, Window,
};

struct Mock {
    source: &'static str,
    items: Vec<(ActivityRef, Detail)>,
}

impl Connector for Mock {
    fn source(&self) -> &'static str {
        self.source
    }
    fn list(&self, window: Window) -> Result<Vec<ActivityRef>, SyncError> {
        let from = chrono::DateTime::parse_from_rfc3339(&window.from)
            .unwrap()
            .with_timezone(&Utc);
        let to = chrono::DateTime::parse_from_rfc3339(&window.to)
            .unwrap()
            .with_timezone(&Utc);
        Ok(self
            .items
            .iter()
            .filter(|(r, _)| {
                chrono::DateTime::parse_from_rfc3339(&r.start_time).unwrap().with_timezone(&Utc)
                    >= from
                    && chrono::DateTime::parse_from_rfc3339(&r.start_time)
                        .unwrap()
                        .with_timezone(&Utc)
                        < to
            })
            .map(|(r, _)| r.clone())
            .collect())
    }
    fn fetch_detail(&self, external_id: &str) -> Result<Detail, SyncError> {
        self.items
            .iter()
            .find(|(r, _)| r.external_id == external_id)
            .map(|(_, d)| d.clone())
            .ok_or_else(|| SyncError::connector(self.source, "unbekannt"))
    }
}

fn item(source: &str, ext: &str, start: &str, dur: f64, dist: f64, sets: usize) -> (ActivityRef, Detail) {
    let payload = format!("{{\"src\":\"{}\",\"id\":\"{}\"}}", source, ext);
    let hash = sha256_hex(payload.as_bytes());
    let aref = ActivityRef {
        external_id: ext.to_string(),
        hash: hash.clone(),
        start_time: start.to_string(),
        sport_type: "running".to_string(),
        duration_s: dur,
    };
    let detail = Detail {
        external_id: ext.to_string(),
        raw_payload: payload,
        hash,
        erg: None,
        strength_sets: (1..=sets)
            .map(|i| StrengthSetData {
                exercise_raw: Some("Bankdruecken".to_string()),
                set_number: i as i64,
                reps: Some(8),
                weight_kg: Some(80.0),
                rpe: None,
                duration_s: None,
                performed_at: start.to_string(),
            })
            .collect(),
        samples: vec![],
        activity: NewActivity {
            start_time: start.to_string(),
            duration_s: dur,
            sport_type: "running".to_string(),
            distance_m: Some(dist),
            calories_kcal: Some(500.0),
            ..Default::default()
        },
    };
    (aref, detail)
}

#[test]
fn review_regression_master_bleibt_bei_garmin() {
    let conn = db::open_in_memory().unwrap();
    let now = Utc.with_ymd_and_hms(2026, 3, 1, 12, 0, 0).unwrap();
    let opts = SyncOptions {
        now,
        ..Default::default()
    };

    let garmin = Mock {
        source: "garmin",
        items: vec![item("garmin", "g1", "2026-02-25T07:00:00Z", 3600.0, 10000.0, 3)],
    };
    let strava = Mock {
        source: "strava",
        items: vec![item("strava", "s1", "2026-02-25T07:00:30Z", 3500.0, 9800.0, 0)],
    };

    let engine = SyncEngine::new(&conn);
    engine.sync_source(&garmin, &opts).unwrap();
    engine.sync_source(&strava, &opts).unwrap();
    MergeEngine::new(&conn).run().unwrap();
    // Erneuter Strava-Sync mit GEAENDERTEM Payload (Strava-Aenderung), 25 Tage
    // nach Aufzeichnung, also ausserhalb des 14-Tage-Detailfensters: Stufe 1
    // erkennt die Hash-Aenderung, Stufe 2 holt das neue Detail.
    let later = now + chrono::Duration::days(25);
    let opts_later = SyncOptions {
        now: later,
        ..Default::default()
    };
    let (mut aref, mut detail) = item("strava", "s1", "2026-02-25T07:00:30Z", 3500.0, 9800.0, 0);
    let payload2 = "{\"src\":\"strava\",\"id\":\"s1\",\"edited\":true}".to_string();
    aref.hash = sha256_hex(payload2.as_bytes());
    detail.hash = aref.hash.clone();
    detail.raw_payload = payload2;
    let strava2 = Mock {
        source: "strava",
        items: vec![(aref, detail)],
    };
    engine.sync_source(&strava2, &opts_later).unwrap();
    engine.sync_source(&garmin, &opts_later).unwrap();

    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM activity", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1, "genau eine Aktivitaet nach Merge");
    let (master, dist, dur): (String, f64, f64) = conn
        .query_row(
            "SELECT source_master, distance_m, duration_s FROM activity",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(master, "garmin", "Master bleibt garmin");
    assert_eq!(dist, 10000.0, "Distanz bleibt die Garmin-Uhr-Distanz, nicht 9800 m von Strava");
    assert_eq!(dur, 3600.0, "Dauer bleibt 3600 s, nicht die Strava-Dauer");
    let sets: i64 = conn
        .query_row("SELECT COUNT(*) FROM strength_set", [], |r| r.get(0))
        .unwrap();
    assert_eq!(sets, 3, "genau 3 Kraftsaetze");
}
