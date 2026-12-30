//! Struktur der Bewertung: was war gut, was geht besser, jeweils mit Bezug
//! (allgemein, Saisonziel, Richtung) und Quelle. Jede Regel mit Wertung
//! braucht eine Quelle aus docs/sportwissen.md; reine Rechnungen (z. B. Pace
//! gegen Zielpace) und eigene Vorgaben (Zeitrahmen) sind als solche markiert.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Bezug {
    Allgemein,
    Saisonziel,
    Richtung,
}

#[derive(Debug, Clone, Serialize)]
pub struct Punkt {
    pub bezug: Bezug,
    /// Anzeigename des Bezugs, z. B. "Allgemein" oder der Titel des Ziels.
    pub label: String,
    pub text: String,
    /// Kurzzeichen der Quelle aus docs/sportwissen.md, z. B. "Nielsen 2014".
    pub quelle: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Bewertung {
    pub gut: Vec<Punkt>,
    pub besser: Vec<Punkt>,
    /// Neutrale Beobachtungen ohne Wertung (z. B. Werte ohne belegte Regel).
    pub hinweise: Vec<String>,
}

impl Bewertung {
    pub fn gut(&mut self, bezug: Bezug, label: &str, text: impl Into<String>, quelle: Option<&str>) {
        self.gut.push(Punkt {
            bezug,
            label: label.to_string(),
            text: text.into(),
            quelle: quelle.map(str::to_string),
        });
    }

    pub fn besser(&mut self, bezug: Bezug, label: &str, text: impl Into<String>, quelle: Option<&str>) {
        self.besser.push(Punkt {
            bezug,
            label: label.to_string(),
            text: text.into(),
            quelle: quelle.map(str::to_string),
        });
    }

    pub fn hinweis(&mut self, text: impl Into<String>) {
        self.hinweise.push(text.into());
    }

    fn zeile(p: &Punkt) -> String {
        let label = if p.bezug == Bezug::Allgemein { String::new() } else { format!("{}: ", p.label) };
        let quelle = p.quelle.as_ref().map(|q| format!(" [{q}]")).unwrap_or_default();
        format!("- {label}{}{quelle}", p.text)
    }

    /// Text fuer Telegram; die App zeigt die Punkte einzeln.
    pub fn render(&self, kopf: &str, zielzeile: Option<&str>) -> String {
        let mut out = vec![kopf.to_string()];
        if !self.gut.is_empty() {
            out.push("Das war gut:".to_string());
            out.extend(self.gut.iter().map(Self::zeile));
        }
        if !self.besser.is_empty() {
            out.push("Das geht besser:".to_string());
            out.extend(self.besser.iter().map(Self::zeile));
        }
        if self.gut.is_empty() && self.besser.is_empty() && self.hinweise.is_empty() {
            out.push("Für eine Einordnung fehlen noch Vergleichswerte aus den letzten Wochen oder ein Ziel.".to_string());
        }
        for h in &self.hinweise {
            out.push(h.clone());
        }
        if let Some(z) = zielzeile {
            out.push(z.to_string());
        }
        out.join("\n")
    }

    /// Verbesserungen als Text fuer activity_analysis.suggestions.
    pub fn suggestions(&self) -> Option<String> {
        if self.besser.is_empty() {
            None
        } else {
            Some(self.besser.iter().map(Self::zeile).collect::<Vec<_>>().join("\n"))
        }
    }
}
