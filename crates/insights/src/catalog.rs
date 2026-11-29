//! Kuratierter Vorschlags-Katalog. Liegt als JSON lokal im Benutzerprofil
//! (z. B. <app config>/sportpult/suggestions.json) und wird NICHT ins Repo committet.

use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub id: String,
    pub title: String,
    pub body: String,
    /// Greift, wenn eine der Angaben passt. Leer = gilt fuer alles.
    #[serde(default)]
    pub applies_exercise: Vec<String>,
    #[serde(default)]
    pub applies_muscle_group: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SuggestionCatalog {
    #[serde(default)]
    pub entries: Vec<CatalogEntry>,
}

impl SuggestionCatalog {
    /// Laedt den Katalog aus einer lokalen JSON-Datei.
    pub fn load(path: &Path) -> Result<Self, std::io::Error> {
        let text = std::fs::read_to_string(path)?;
        serde_json::from_str(&text).map_err(|e| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string())
        })
    }

    /// Passenden Eintrag finden: Uebung (kanonischer Name) oder Muskelgruppe.
    pub fn find(&self, exercise_canonical: &str, muscle_groups: &[String]) -> Option<&CatalogEntry> {
        self.entries
            .iter()
            .find(|e| {
                (e.applies_exercise.is_empty()
                    || e.applies_exercise.iter().any(|x| x == exercise_canonical))
                    && (e.applies_muscle_group.is_empty()
                        || e.applies_muscle_group.iter().any(|m| muscle_groups.contains(m)))
            })
            .or_else(|| self.entries.iter().find(|e| e.applies_exercise.is_empty() && e.applies_muscle_group.is_empty()))
    }
}

/// Generischer Fallback, wenn kein Katalog lokal liegt. Kein kuratierter Inhalt.
pub fn generic_suggestion() -> &'static str {
    "Kurz Variation einbauen (andere Wiederholungszahl oder Griffvariante) oder eine Deload-Woche testen."
}

pub fn load_catalog(path: &Path) -> Result<SuggestionCatalog, std::io::Error> {
    SuggestionCatalog::load(path)
}
