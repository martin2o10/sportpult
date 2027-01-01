//! Der Abgleich mit Garmin ohne die App, zum Verbessern des Rechenkerns.
//! Liest nur und gibt nur Abweichungen aus.
//!
//! cargo run --release -p sportpult-analysis --example abgleich -- <sportpult.db> <Ordner originale>

use sportpult_core::rusqlite::{Connection, OpenFlags};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().collect();
    let [_, db, ordner] = a.as_slice() else { return Err("Aufruf: abgleich <sportpult.db> <Ordner originale>".into()) };
    let conn = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let ordner = std::path::Path::new(ordner);
    let r = sportpult_analysis::abgleich::berechnen(&conn, chrono::Utc::now(), |p| sportpult_verlauf::aus_zip(&std::fs::read(ordner.join(p)).ok()?).ok())?;
    println!("{} Einheiten", r.einheiten);
    for z in r.zeilen {
        println!("{:<26} n={:<4} typisch {:5.1} %  90 % unter {:5.1} %  {}", z.name, z.anzahl, z.typisch, z.meist, z.urteil);
    }
    Ok(())
}
