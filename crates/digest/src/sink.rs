//! Zustell-Sinks fuer den Digest. Datei-Outbox lokal, SMTP spaeter.
//! Secrets (SMTP-Zugang) liegen nur im SecretStore, nie hier.

use std::path::{Path, PathBuf};

use crate::digest::WeeklyDigest;

#[derive(Debug, thiserror::Error)]
pub enum SinkError {
    #[error("IO-Fehler: {0}")]
    Io(#[from] std::io::Error),
}

pub trait DigestSink {
    fn send(&self, digest: &WeeklyDigest) -> Result<(), SinkError>;
}

/// Schreibt den Digest als Textdatei in ein lokales Outbox-Verzeichnis.
pub struct FileSink {
    outbox: PathBuf,
}

impl FileSink {
    pub fn new(outbox: impl AsRef<Path>) -> Self {
        Self {
            outbox: outbox.as_ref().to_path_buf(),
        }
    }
}

impl DigestSink for FileSink {
    fn send(&self, digest: &WeeklyDigest) -> Result<(), SinkError> {
        std::fs::create_dir_all(&self.outbox)?;
        let name = format!(
            "digest-{}.txt",
            digest.week_start.replace([':', 'T', 'Z'], "").replace('-', "")
        );
        std::fs::write(self.outbox.join(name), digest.to_text())?;
        Ok(())
    }
}
