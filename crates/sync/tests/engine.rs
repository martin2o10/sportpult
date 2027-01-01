//! Fixture-Tests fuer die Sync-Engine: Lookback, Hash, Upsert, Historie,
//! gestufte Pruefung, manueller Neuabgleich. Keine echten Quelldaten.

use chrono::{Duration, TimeZone, Utc};
use sportpult_core::{db, hash::sha256_hex};
use sportpult_sync::{
    ActivityRef, Connector, Detail, NewActivity, SyncEngine, SyncError, SyncOptions, Window,
};

/// Mock-Connector aus Fixtures im Speicher.
struct MockConnector {
    source: &'static str,
    items: Vec<(ActivityRef, Detail)>,
}

impl MockConnector {
    fn new(source: &'static str, items: Vec<(ActivityRef, Detail)>) -> Self {
        Self { source, items }
    }
}

impl Connector for MockConnector {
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
                let t = chrono::DateTime::parse_from_rfc3339(&r.start_time)
                    .unwrap()
                    .with_timezone(&Utc);
                t >= from && t < to
            })
            .map(|(r, _)| r.clone())
            .collect())
    }

    fn fetch_detail(&self, external_id: &str) -> Result<Detail, SyncError> {
        self.items
            .iter()
            .find(|(r, _)| r.external_id == external_id)
            .map(|(_, d)| d.clone())
            .ok_or_else(|| SyncError::connector(self.source, "unbekannte external_id"))
    }
}

fn fixture(start: &str, sport: &str, dur: f64, dist: f64, payload: &str) -> (ActivityRef, Detail) {
    let hash = sha256_hex(payload.as_bytes());
    let aref = ActivityRef {
        external_id: format!("id-{}", start),
        hash: hash.clone(),
        start_time: start.to_string(),
        sport_type: sport.to_string(),
        duration_s: dur,
    };
    let detail = Detail {
        external_id: aref.external_id.clone(),
        raw_payload: payload.to_string(),
        hash,
        erg: None,
        strength_sets: vec![],
        samples: vec![],
        activity: NewActivity {
            start_time: start.to_string(),
            duration_s: dur,
            sport_type: sport.to_string(),
            source_sport: None,
            distance_m: Some(dist),
            calories_kcal: Some(500.0),
            training_effect: Some(3.2),
            name: Some("Fixture Lauf".to_string()),
            avg_heart_rate: Some(140),
            max_heart_rate: Some(165),
            elevation_gain_m: Some(120.0),
        },
    };
    (aref, detail)
}

fn opts_at(now: DateTime) -> SyncOptions {
    SyncOptions {
        now,
        ..Default::default()
    }
}

type DateTime = chrono::DateTime<Utc>;

fn dt(s: &str) -> DateTime {
    Utc.with_ymd_and_hms(
        s[0..4].parse().unwrap(),
        s[5..7].parse().unwrap(),
        s[8..10].parse().unwrap(),
        s[11..13].parse().unwrap(),
        s[14..16].parse().unwrap(),
        s[17..19].parse().unwrap(),
    )
    .unwrap()
}

#[test]
fn erster_sync_importiert_alle_im_fenster() {
    let conn = db::open_in_memory().unwrap();
    let now = dt("2026-03-01T12:00:00Z");
    let items = vec![
        fixture("2026-02-25T07:00:00Z", "running", 3600.0, 10000.0, "{\"a\":1}"),
        fixture("2026-01-10T07:00:00Z", "running", 1800.0, 5000.0, "{\"a\":2}"), // ausserhalb 30d
    ];
    let c = MockConnector::new("mock", items);
    let report = SyncEngine::new(&conn)
        .sync_source(&c, &opts_at(now))
        .unwrap();
    assert_eq!(report.listed, 1, "nur das Fenster zaehlt");
    assert_eq!(report.new, 1);
    assert_eq!(report.upserted, 1);
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM activity", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1);
    let master: String = conn
        .query_row("SELECT source_master FROM activity", [], |r| r.get(0))
        .unwrap();
    assert_eq!(master, "mock");
}

#[test]
fn zweiter_sync_ohne_aenderung_ist_unchanged() {
    let conn = db::open_in_memory().unwrap();
    let now = dt("2026-03-01T12:00:00Z");
    let items = vec![fixture("2026-02-25T07:00:00Z", "running", 3600.0, 10000.0, "{\"a\":1}")];
    let c = MockConnector::new("mock", items);
    let engine = SyncEngine::new(&conn);
    let opts = opts_at(now);
    engine.sync_source(&c, &opts).unwrap();
    // 20 Tage nach Aufzeichnung: ausserhalb des 14-Tage-Detailfensters
    let later = now + Duration::days(20);
    let report = engine
        .sync_source(&c, &opts_at(later))
        .unwrap();
    assert_eq!(report.unchanged, 1);
    assert_eq!(report.details_fetched, 0, "kein Detailabruf bei gleichem Hash");
    assert_eq!(report.upserted, 0);
}

#[test]
fn hash_aenderung_erzwingt_detailabruf_und_schreibt_historie() {
    let conn = db::open_in_memory().unwrap();
    let now = dt("2026-03-01T12:00:00Z");
    let opts = opts_at(now);
    let engine = SyncEngine::new(&conn);

    let c1 = MockConnector::new("mock", vec![fixture(
        "2026-02-25T07:00:00Z",
        "running",
        3600.0,
        10000.0,
        "{\"a\":1}",
    )]);
    engine.sync_source(&c1, &opts).unwrap();

    // gleiche external_id, neuer Payload, 20 Tage spaeter (ausserhalb Detailfenster)
    let (mut aref, mut detail) = fixture("2026-02-25T07:00:00Z", "running", 3700.0, 10200.0, "{\"a\":2}");
    aref.hash = sha256_hex(b"{\"a\":2}");
    detail.hash = aref.hash.clone();
    let c2 = MockConnector::new("mock", vec![(aref, detail)]);
    let later = now + Duration::days(20);
    let report = engine.sync_source(&c2, &opts_at(later)).unwrap();
    assert_eq!(report.changed, 1);
    assert_eq!(report.details_fetched, 1);

    let dur: f64 = conn
        .query_row("SELECT duration_s FROM activity", [], |r| r.get(0))
        .unwrap();
    assert_eq!(dur, 3700.0, "Upsert hat die Dauer aktualisiert");
    let hist: i64 = conn
        .query_row("SELECT COUNT(*) FROM activity_history", [], |r| r.get(0))
        .unwrap();
    assert_eq!(hist, 1, "alte Version liegt in der Historie");
    let snapshot: String = conn
        .query_row(
            "SELECT snapshot FROM activity_history ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(snapshot.contains("3600"), "Snapshot enthaelt die alte Dauer");
}

#[test]
fn aktives_fenster_prueft_details_immer_aber_ohne_aenderung_kein_upsert() {
    let conn = db::open_in_memory().unwrap();
    let now = dt("2026-03-01T12:00:00Z");
    let opts = opts_at(now);
    let engine = SyncEngine::new(&conn);
    // Aufzeichnung vor 5 Tagen, Hash bleibt gleich
    let items = vec![fixture("2026-02-24T07:00:00Z", "running", 3600.0, 10000.0, "{\"a\":1}")];
    let c = MockConnector::new("mock", items);
    engine.sync_source(&c, &opts).unwrap();
    let report = engine.sync_source(&c, &opts).unwrap();
    assert_eq!(
        report.details_fetched, 1,
        "innerhalb von 14 Tagen nach Aufzeichnung wird das Detail immer geprueft"
    );
    assert_eq!(report.unchanged, 1, "gleicher Detail-Hash zaehlt als unchanged");
    assert_eq!(report.changed, 0, "kein Upsert ohne echte Aenderung");
    let hist: i64 = conn
        .query_row("SELECT COUNT(*) FROM activity_history", [], |r| r.get(0))
        .unwrap();
    assert_eq!(hist, 0, "keine Historienzeile ohne echte Aenderung");
}

fn fixture_with_sets(start: &str, payload: &str, sets: usize) -> (ActivityRef, Detail) {
    let (mut aref, mut detail) = fixture(start, "strength", 3600.0, 0.0, payload);
    aref.sport_type = "strength".to_string();
    detail.activity.sport_type = "strength".to_string();
    detail.strength_sets = (1..=sets)
        .map(|i| sportpult_sync::StrengthSetData {
            exercise_raw: Some("Bankdruecken".to_string()),
            set_number: i as i64,
            reps: Some(8),
            weight_kg: Some(80.0),
            rpe: None,
            duration_s: None,
            performed_at: start.to_string(),
        })
        .collect();
    (aref, detail)
}

#[test]
fn kraftsaetze_werden_beim_erneuten_detailabruf_nicht_doppelt_angelegt() {
    let conn = db::open_in_memory().unwrap();
    let now = dt("2026-03-01T12:00:00Z");
    let opts = opts_at(now);
    let engine = SyncEngine::new(&conn);
    let c = MockConnector::new(
        "mock",
        vec![fixture_with_sets("2026-02-28T07:00:00Z", "{\"a\":1}", 3)],
    );
    engine.sync_source(&c, &opts).unwrap();
    // zweiter Lauf im 14-Tage-Fenster: Details werden geprueft, aber nichts doppelt
    let report = engine.sync_source(&c, &opts).unwrap();
    assert_eq!(report.details_fetched, 1);
    let sets: i64 = conn
        .query_row("SELECT COUNT(*) FROM strength_set", [], |r| r.get(0))
        .unwrap();
    assert_eq!(sets, 3, "Kraftsaetze bleiben bei 3, nicht 6");
}

#[test]
fn geaenderter_payload_landet_eine_history_zeile_und_alte_rohfassung() {
    let conn = db::open_in_memory().unwrap();
    let now = dt("2026-03-01T12:00:00Z");
    let opts = opts_at(now);
    let engine = SyncEngine::new(&conn);
    let c1 = MockConnector::new("mock", vec![fixture(
        "2026-02-20T07:00:00Z",
        "running",
        3600.0,
        10000.0,
        "{\"a\":1}",
    )]);
    engine.sync_source(&c1, &opts).unwrap();
    // 20 Tage spaeter, neuer Payload, neuer Hash
    let (mut aref, mut detail) = fixture("2026-02-20T07:00:00Z", "running", 3700.0, 10200.0, "{\"a\":2}");
    aref.hash = sha256_hex(b"{\"a\":2}");
    detail.hash = aref.hash.clone();
    let c2 = MockConnector::new("mock", vec![(aref, detail)]);
    let later = now + Duration::days(20);
    engine.sync_source(&c2, &opts_at(later)).unwrap();

    let hist: i64 = conn
        .query_row("SELECT COUNT(*) FROM activity_history", [], |r| r.get(0))
        .unwrap();
    assert_eq!(hist, 1, "genau eine Historienzeile");
    let raw_hist: i64 = conn
        .query_row("SELECT COUNT(*) FROM raw_payload_history", [], |r| r.get(0))
        .unwrap();
    assert_eq!(raw_hist, 1, "alte Rohfassung ist aufbewahrt");
    let old_payload: String = conn
        .query_row(
            "SELECT payload FROM raw_payload_history ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(old_payload, "{\"a\":1}", "alte Rohfassung abrufbar");
    let cur_payload: String = conn
        .query_row(
            "SELECT payload FROM raw_payload WHERE source = 'mock'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(cur_payload, "{\"a\":2}");
    let (lh, dh): (String, String) = conn
        .query_row(
            "SELECT list_hash, detail_hash FROM raw_payload WHERE source = 'mock'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(lh, sha256_hex(b"{\"a\":2}"), "list_hash getrennt vom detail_hash");
    assert_eq!(dh, sha256_hex(b"{\"a\":2}"));
}

#[test]
fn resync_range_holt_aeltere_nachtraege() {
    let conn = db::open_in_memory().unwrap();
    let now = dt("2026-03-01T12:00:00Z");
    let opts = opts_at(now);
    let engine = SyncEngine::new(&conn);
    // Erster Lauf: nur letzte 30 Tage, alter Nachtrag fehlt noch
    let c1 = MockConnector::new("mock", vec![fixture(
        "2026-02-20T07:00:00Z",
        "running",
        3600.0,
        10000.0,
        "{\"a\":1}",
    )]);
    engine.sync_source(&c1, &opts).unwrap();
    // spaeter Nachtrag vom 10.01. (ausserhalb 30d)
    let c2 = MockConnector::new("mock", vec![
        fixture("2026-02-20T07:00:00Z", "running", 3600.0, 10000.0, "{\"a\":1}"),
        fixture("2026-01-10T07:00:00Z", "cycling", 5400.0, 40000.0, "{\"a\":9}"),
    ]);
    let from = dt("2026-01-01T00:00:00Z");
    let to = dt("2026-02-01T00:00:00Z");
    let report = engine.resync_range(&c2, from, to, &opts).unwrap();
    assert_eq!(report.listed, 1);
    assert_eq!(report.new, 1, "Nachtrag wird per manuellem Neuabgleich importiert");
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM activity", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 2);
}

#[test]
fn sync_state_wird_aktualisiert_und_fehler_landen_drin() {
    let conn = db::open_in_memory().unwrap();
    let now = dt("2026-03-01T12:00:00Z");
    let opts = opts_at(now);
    let engine = SyncEngine::new(&conn);
    let c = MockConnector::new("mock", vec![fixture(
        "2026-02-25T07:00:00Z",
        "running",
        3600.0,
        10000.0,
        "{\"a\":1}",
    )]);
    engine.sync_source(&c, &opts).unwrap();
    let (ws, we, stats): (String, String, String) = conn
        .query_row(
            "SELECT window_start, window_end, stats FROM sync_state WHERE source = 'mock'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(ws, "2026-01-30T12:00:00Z");
    assert_eq!(we, "2026-03-01T12:00:00Z");
    assert!(stats.contains("\"new\":1"));
    assert!(!stats.contains("secret"), "Stats enthalten keine Secrets");
}

#[test]
fn fehler_beim_3_detailabruf_bricht_lauf_nicht_ab_und_naechster_lauf_holt_nach() {
    let conn = db::open_in_memory().unwrap();
    let now = dt("2026-03-01T12:00:00Z");
    let opts = opts_at(now);

    struct TeilweiseKaputt {
        items: Vec<(ActivityRef, Detail)>,
    }
    impl Connector for TeilweiseKaputt {
        fn source(&self) -> &'static str {
            "mock"
        }
        fn list(&self, _w: Window) -> Result<Vec<ActivityRef>, SyncError> {
            Ok(self.items.iter().map(|(r, _)| r.clone()).collect())
        }
        fn fetch_detail(&self, external_id: &str) -> Result<Detail, SyncError> {
            if external_id == "id-2026-02-20T07:00:00Z" {
                return Err(SyncError::connector("mock", "429 simuliert"));
            }
            self.items
                .iter()
                .find(|(r, _)| r.external_id == external_id)
                .map(|(_, d)| d.clone())
                .ok_or_else(|| SyncError::connector("mock", "unbekannt"))
        }
    }

    let items = vec![
        fixture("2026-02-20T07:00:00Z", "running", 1800.0, 5000.0, "{\"a\":1}"),
        fixture("2026-02-21T07:00:00Z", "running", 3600.0, 10000.0, "{\"a\":2}"),
        fixture("2026-02-22T07:00:00Z", "running", 2700.0, 8000.0, "{\"a\":3}"),
    ];
    let c = TeilweiseKaputt { items: items.clone() };
    let engine = SyncEngine::new(&conn);
    let report = engine.sync_source(&c, &opts).unwrap();
    assert_eq!(report.upserted, 2, "die beiden anderen wurden importiert");
    assert_eq!(report.failed, vec!["id-2026-02-20T07:00:00Z".to_string()]);
    let stats: String = conn
        .query_row(
            "SELECT stats FROM sync_state WHERE source = 'mock'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(stats.contains("id-2026-02-20T07:00:00Z"), "fehlende ID in sync_state: {}", stats);

    // nächster Lauf holt den fehlenden nach (jetzt ohne Fehler)
    struct OkConnector {
        items: Vec<(ActivityRef, Detail)>,
    }
    impl Connector for OkConnector {
        fn source(&self) -> &'static str {
            "mock"
        }
        fn list(&self, _w: Window) -> Result<Vec<ActivityRef>, SyncError> {
            Ok(self.items.iter().map(|(r, _)| r.clone()).collect())
        }
        fn fetch_detail(&self, external_id: &str) -> Result<Detail, SyncError> {
            self.items
                .iter()
                .find(|(r, _)| r.external_id == external_id)
                .map(|(_, d)| d.clone())
                .ok_or_else(|| SyncError::connector("mock", "unbekannt"))
        }
    }
    let c2 = OkConnector { items };
    let report2 = engine.sync_source(&c2, &opts).unwrap();
    assert_eq!(report2.new, 1, "fehlender Eintrag wird nachgeholt");
    assert!(report2.failed.is_empty());
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM activity", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 3);
}

#[test]
fn fenster_startet_ab_letztem_erfolg_keine_luecke_bei_pause() {
    let conn = db::open_in_memory().unwrap();
    let now = dt("2026-03-01T12:00:00Z");
    let opts = opts_at(now);
    let engine = SyncEngine::new(&conn);
    // letzter Erfolg vor 60 Tagen eintragen
    conn.execute(
        "INSERT INTO sync_state (source, last_success_at) VALUES ('mock', '2026-01-30T12:00:00Z')",
        [],
    )
    .unwrap();
    let items = vec![fixture("2026-02-10T07:00:00Z", "running", 3600.0, 10000.0, "{\"a\":1}")];
    let c = MockConnector::new("mock", items);
    let report = engine.sync_source(&c, &opts).unwrap();
    assert_eq!(
        report.window_from, "2026-01-30T12:00:00Z",
        "Fenster geht bis zum letzten Erfolg zurueck, keine Luecke"
    );
    assert_eq!(report.new, 1);
}

#[test]
fn connector_fehler_werden_in_sync_state_gespeichert() {
    let conn = db::open_in_memory().unwrap();
    let now = dt("2026-03-01T12:00:00Z");
    struct Broken;
    impl Connector for Broken {
        fn source(&self) -> &'static str {
            "broken"
        }
        fn list(&self, _w: Window) -> Result<Vec<ActivityRef>, SyncError> {
            Err(SyncError::connector("broken", "429 Too Many Requests"))
        }
        fn fetch_detail(&self, _id: &str) -> Result<Detail, SyncError> {
            unimplemented!()
        }
    }
    let engine = SyncEngine::new(&conn);
    let res = engine.sync_source(&Broken, &opts_at(now));
    assert!(res.is_err());
    let err: String = conn
        .query_row(
            "SELECT last_error FROM sync_state WHERE source = 'broken'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(err.contains("429"));
}

#[test]
fn validate_range_prueft_eingaben() {
    use sportpult_sync::engine::validate_range;
    let now = dt("2026-03-01T12:00:00Z");
    assert!(validate_range(dt("2026-02-01T00:00:00Z"), dt("2026-02-10T00:00:00Z"), now).is_ok());
    assert!(validate_range(dt("2026-02-10T00:00:00Z"), dt("2026-02-01T00:00:00Z"), now).is_err(), "from nach to ist ungueltig");
    assert!(validate_range(dt("2026-02-01T00:00:00Z"), dt("2026-03-02T00:00:00Z"), now).is_err(), "to in der Zukunft ist ungueltig");
}

#[test]
fn detailaenderung_bei_gleichem_listenhash_ausserhalb_14_tage_wird_uebersehen_dokumentiert() {
    // Bekanntes, dokumentiertes Verhalten (Review P11): Aenderung nur am Detail,
    // gleicher Listen-Hash, ausserhalb des 14-Tage-Fensters -> Stufe 1 sieht keine
    // Aenderung, Stufe 2 wird nicht ausgefuehrt. Bewusst so im Sync-Vertrag.
    let conn = db::open_in_memory().unwrap();
    let now = dt("2026-03-01T12:00:00Z");
    let opts = opts_at(now);
    let engine = SyncEngine::new(&conn);
    let c1 = MockConnector::new("mock", vec![fixture(
        "2026-02-01T07:00:00Z",
        "running",
        3600.0,
        10000.0,
        "{\"a\":1}",
    )]);
    engine.sync_source(&c1, &opts).unwrap();

    // 9 Tage vor now (2026-02-20): ausserhalb 14-Tage-Fenster, im Lookback
    let later = now - Duration::days(9); // 2026-02-20: ausserhalb 14-Tage-Fenster, im Lookback
    let (aref, mut detail) = fixture("2026-02-01T07:00:00Z", "running", 3600.0, 10000.0, "{\"a\":1}");
    // nur das Detail aendern, der Listen-Hash (aref.hash) bleibt der alte
    detail.raw_payload = "{\"a\":999}".to_string();
    detail.hash = sha256_hex(b"{\"a\":999}");
    detail.activity.duration_s = 9999.0;
    let c2 = MockConnector::new("mock", vec![(aref, detail)]);
    let report = engine.sync_source(&c2, &opts_at(later)).unwrap();
    assert_eq!(report.unchanged, 1, "Stufe 1 sieht gleichen Listen-Hash -> Detail wird nicht geprueft");
    let dur: f64 = conn
        .query_row("SELECT duration_s FROM activity", [], |r| r.get(0))
        .unwrap();
    assert_eq!(dur, 3600.0, "Aenderung am Detail bleibt aussen vor (dokumentiert)");
}

#[test]
fn alte_korrektur_und_loeschung_in_der_quelle_kommen_an() {
    let conn = db::open_in_memory().unwrap();
    let now = dt("2026-03-01T12:00:00Z");
    let zehn_jahre = now - chrono::Duration::days(3650);
    let opts = opts_at(now);
    let engine = SyncEngine::new(&conn);
    let alt = |km: f64, roh: &str| fixture("2019-05-01T07:00:00Z", "running", 3600.0, km, roh);
    let andere = || fixture("2020-05-01T07:00:00Z", "running", 1800.0, 5000.0, "b");

    let c = MockConnector::new("mock", vec![alt(10_000.0, "a1"), andere()]);
    let r = engine.resync_range(&c, zehn_jahre, now, &opts).unwrap();
    assert_eq!((r.new, r.missing), (2, 0));

    // Sieben Jahre alte Aktivitaet nachtraeglich korrigiert
    let c = MockConnector::new("mock", vec![alt(9_000.0, "a2"), andere()]);
    let r = engine.resync_range(&c, zehn_jahre, now, &opts).unwrap();
    assert_eq!((r.changed, r.changed_ids.len(), r.unchanged), (1, 1, 1));
    let id = r.changed_ids[0];
    let km: f64 = conn.query_row("SELECT distance_m FROM activity WHERE id = ?1", [id], |r| r.get(0)).unwrap();
    assert_eq!(km, 9_000.0);

    // In der Quelle geloescht: bleibt lokal, wird aber vermerkt
    assert!(sportpult_sync::engine::entfernen(&conn, id).is_err(), "noch in der Quelle");
    let c = MockConnector::new("mock", vec![andere()]);
    assert_eq!(engine.resync_range(&c, zehn_jahre, now, &opts).unwrap().missing, 1);
    assert_eq!(engine.resync_range(&c, zehn_jahre, now, &opts).unwrap().missing, 0, "nur einmal gemeldet");
    let leer = MockConnector::new("mock", vec![]);
    assert_eq!(engine.resync_range(&leer, zehn_jahre, now, &opts).unwrap().missing, 0, "leere Liste ist eine Stoerung");
    let n = |t: &str| conn.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(n("activity"), 2);
    sportpult_sync::engine::entfernen(&conn, id).unwrap();
    assert_eq!((n("activity"), n("raw_payload"), n("activity_source_link")), (1, 1, 1));
}

/// Saetze koennen sich aendern, ohne dass der Listeneintrag anders aussieht.
#[test]
fn korrigierte_saetze_alter_krafteinheiten_kommen_an() {
    use sportpult_sync::connector::StrengthSetData;
    let conn = db::open_in_memory().unwrap();
    let einheit = |start: &str, kg: f64| {
        let (r, mut d) = fixture(start, "strength", 1800.0, 0.0, "{\"liste\":1}");
        d.hash = sha256_hex(format!("{start}{kg}").as_bytes());
        d.strength_sets = vec![StrengthSetData { exercise_raw: Some("Kniebeuge".into()), set_number: 1, reps: Some(8), weight_kg: Some(kg), rpe: None, duration_s: None, performed_at: start.into() }];
        (r, d)
    };
    let tage = ["2026-02-10T07:00:00Z", "2025-11-01T07:00:00Z", "2024-05-01T07:00:00Z"];
    let quelle = |kg| MockConnector::new("mock", tage.iter().map(|t| einheit(t, kg)).collect());
    let engine = SyncEngine::new(&conn);
    let (von, jetzt) = (dt("2020-01-01T00:00:00Z"), dt("2026-03-20T12:00:00Z"));
    engine.resync_range(&quelle(50.0), von, jetzt, &opts_at(jetzt)).unwrap();
    let kilo = || -> Vec<f64> { conn.prepare("SELECT weight_kg FROM strength_set ORDER BY performed_at DESC").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect() };
    let spaeter = |std: i64, kg: f64| {
        let t = jetzt + Duration::hours(std);
        engine.resync_range(&quelle(kg), von, t, &opts_at(t)).unwrap()
    };
    assert_eq!(spaeter(1, 60.0).changed, 1);
    assert_eq!(kilo(), [60.0, 50.0, 50.0], "bis 90 Tage immer, aeltere wurden eben erst verglichen");
    spaeter(24, 60.0);
    assert_eq!(kilo(), [60.0, 60.0, 50.0], "im ersten Jahr taeglich");
    let r = spaeter(24 * 31, 60.0);
    assert_eq!((r.changed, kilo()), (1, vec![60.0, 60.0, 60.0]), "danach monatlich");

    // Eine einzelne sofort, ohne den Stand des Abgleichs zu verschieben.
    let stand = || conn.query_row("SELECT last_success_at FROM sync_state", [], |r| r.get::<_, String>(0)).unwrap();
    let vorher = stand();
    let r = engine.neu_laden(&quelle(70.0), dt(tage[2]), jetzt + Duration::days(40)).unwrap();
    assert_eq!((r.listed, r.changed, kilo(), stand()), (1, 1, vec![60.0, 60.0, 70.0], vorher));
}
