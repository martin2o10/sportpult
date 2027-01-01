//! Ein Schritt zurueck. Vor jeder Aenderung des Nutzers haelt `merken` den Stand
//! der betroffenen Tabellen fest, nur fuer die laufende Sitzung (TEMP). Es gibt
//! genau einen Schritt: der Knopf steht direkt in der Meldung zur Aenderung.

use sportpult_core::rusqlite::{Connection, OptionalExtension};

use crate::PlanFehler;

/// Eltern vor Kindern, damit die Verweise beim Einfuegen stimmen.
const TABELLEN: [&str; 8] = ["goals", "ziel_strecke", "training_plan_text", "planned_workouts", "plan_feedback", "uebung_wunsch", "schwachstelle", "schwachstelle_eintrag"];
/// Einstellungen, die zu denselben Aenderungen gehoeren.
const SCHLUESSEL: &str = "'plan_vorschlag', 'plan_auftrag', 'training_profile', 'wiedereinstieg_ab', 'schwachstellen_im_plan', 'uebung_fokus', 'uebung_der_woche'";

pub fn merken(conn: &Connection) -> Result<(), PlanFehler> {
    for t in TABELLEN {
        conn.execute_batch(&format!("DROP TABLE IF EXISTS temp.r_{t}; CREATE TEMP TABLE r_{t} AS SELECT * FROM main.{t};"))?;
    }
    conn.execute_batch(&format!("DROP TABLE IF EXISTS temp.r_meta; CREATE TEMP TABLE r_meta AS SELECT key, value FROM main.app_meta WHERE key IN ({SCHLUESSEL});"))?;
    Ok(())
}

/// Stellt den gemerkten Stand her. `false`, wenn es keinen gibt.
pub fn zurueck(conn: &Connection) -> Result<bool, PlanFehler> {
    let da: Option<i64> = conn.query_row("SELECT 1 FROM temp.sqlite_master WHERE name = 'r_goals'", [], |r| r.get(0)).optional()?;
    if da.is_none() {
        return Ok(false);
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute_batch("PRAGMA defer_foreign_keys = ON;")?;
    // Einspielen statt leeren und neu fuellen: Loeschen wuerde andere Tabellen mitnehmen.
    for t in TABELLEN {
        let spalten: Vec<(String, bool)> = tx.prepare(&format!("PRAGMA main.table_info({t})"))?.query_map([], |r| Ok((r.get(1)?, r.get::<_, i64>(5)? > 0)))?.collect::<Result<_, _>>()?;
        let schluessel = spalten.iter().find(|s| s.1).map_or("rowid", |s| s.0.as_str());
        let setzen = spalten.iter().filter(|s| !s.1).map(|s| format!("{0} = excluded.{0}", s.0)).collect::<Vec<_>>().join(", ");
        tx.execute_batch(&format!(
            "DELETE FROM main.{t} WHERE {schluessel} NOT IN (SELECT {schluessel} FROM temp.r_{t});
             INSERT INTO main.{t} SELECT * FROM temp.r_{t} WHERE true ON CONFLICT({schluessel}) DO UPDATE SET {setzen};"
        ))?;
    }
    tx.execute_batch(&format!("DELETE FROM main.app_meta WHERE key IN ({SCHLUESSEL}); INSERT INTO main.app_meta (key, value) SELECT key, value FROM temp.r_meta; DROP TABLE temp.r_meta;"))?;
    for t in TABELLEN {
        tx.execute_batch(&format!("DROP TABLE temp.r_{t};"))?;
    }
    tx.commit()?;
    Ok(true)
}
