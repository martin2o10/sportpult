//! Wochen-Digest und Zustellung (M5).
//!
//! Digest wird lokal gerendert und ueber einen Sink zugestellt (Datei-Outbox,
//! spaeter SMTP). Telegram-Bot arbeitet per Long-Polling ohne eigenen Server,
//! Inline-Buttons fuer Annehmen/Verwerfen von Insights.

pub mod digest;
pub mod sink;
pub mod telegram;

pub use digest::{WeeklyDigest, render_week};
pub use sink::{DigestSink, FileSink, SinkError};
pub use telegram::{Bot, TelegramApi, TelegramError, TelegramHttpClient, Update};
