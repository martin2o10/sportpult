//! Vereinigung mit grosser Historie (10 Jahre): muss in Sekunden fertig sein.

use sportpult_core::db;
use sportpult_sync::MergeEngine;

#[test]
fn viertausend_aktivitaeten_in_wenigen_sekunden() {
    let conn = db::open_in_memory().unwrap();
    let tx = conn.unchecked_transaction().unwrap();
    for i in 0..4000i64 {
        // jede zehnte Einheit liegt doppelt vor (Garmin und Concept2)
        let quellen: &[&str] = if i % 10 == 0 { &["garmin", "concept2"] } else { &["garmin"] };
        for q in quellen {
            tx.execute(
                "INSERT INTO activity (start_time, duration_s, sport_type, source_master)
                 VALUES (strftime('%Y-%m-%dT%H:%M:%SZ', '2016-01-01', ?1 || ' hours'), 1800, 'rowing', ?2)",
                (i * 20, q),
            )
            .unwrap();
            tx.execute(
                "INSERT INTO activity_source_link (activity_id, source, external_id) VALUES (last_insert_rowid(), ?1, ?2)",
                (q, i.to_string()),
            )
            .unwrap();
        }
    }
    tx.commit().unwrap();
    let t = std::time::Instant::now();
    assert_eq!(MergeEngine::new(&conn).run().unwrap().merged, 400);
    assert!(t.elapsed().as_secs() < 20, "zu langsam: {:?}", t.elapsed());
}
