//! Quell-Connectors (M2 Garmin, M3 Strava und Concept2).
//!
//! Alle Connectors sind nur lesend. Secrets kommen ueber den SecretStore
//! und verlassen den Prozess nicht. HTTP laeuft ueber das HttpClient-Trait,
//! damit Tests ohne echte API mit Fixtures laufen.

pub mod concept2;
pub mod garmin;
pub mod gesundheit;
pub mod http;
pub mod originale;
pub mod orte;
pub mod sanitize;
pub mod strava;
pub mod wetter;
pub mod zugang;

pub use http::{HttpClient, HttpError, HttpResponse, UreqClient};
pub use sanitize::err_status;
