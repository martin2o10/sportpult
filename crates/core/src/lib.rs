//! Sportpult Core: Datenbank, Migrationen, Secret-Handling, Hash-Utilities.
//!
//! Alles hier ist quellenunabhaengig und ohne Netz testbar.

pub use rusqlite;

pub mod db;
pub mod hash;
pub mod migrations;
pub mod secrets;
pub mod sportart;
pub mod uebungen;
