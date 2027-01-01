//! Tipps fuer die naechste Einheit. Nur Inhalte mit Quelle aus
//! docs/sportwissen.md. `begriffe` verweist auf die Erklaerungen in der App
//! (frontend/lexikon.js).

use serde::Serialize;

use crate::text::de;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Tipp {
    pub titel: &'static str,
    pub text: String,
    pub begriffe: &'static [&'static str],
    pub quelle: Option<&'static str>,
}

/// Einstiegseinheiten von Concept2, von leicht nach schwer.
const RUDERN_NAECHSTE: &[&str] = &[
    "Rudere viermal 3 Minuten ganz ruhig, dazwischen je 1 bis 2 Minuten Pause. Es geht nur um einen sauberen Ablauf.",
    "Rudere dreimal 3 Minuten: erst mit 20, dann mit 22, dann mit 24 Schlägen pro Minute. So lernst du, die Schlagzahl zu steuern.",
    "Rudere viermal 5 Minuten: je 2 Minuten mit 20, 2 Minuten mit 22 und 1 Minute mit 24 Schlägen. Dazwischen 2 Minuten locker.",
    "Rudere zweimal 10 Minuten mit 22 bis 26 Schlägen pro Minute und 3 Minuten Pause dazwischen.",
    "Rudere 20 Minuten: abwechselnd 1 Minute kräftig und 1 Minute locker, mit 24 bis 28 Schlägen pro Minute.",
    "Rudere 30 Minuten am Stück und merke dir die Strecke. Wiederhole das alle paar Wochen, dann siehst du deinen Fortschritt.",
];

pub(crate) fn ablauf() -> Tipp {
    Tipp {
        titel: "Der Ablauf",
        text: "Zug: erst die Beine, dann der Oberkörper, zuletzt die Arme. Zurück genau umgekehrt: Arme, Oberkörper, Beine. Das Zurückrollen darf etwa doppelt so lange dauern wie der Zug.".into(),
        begriffe: &["zug", "freilauf"],
        quelle: Some("BR-Tech"),
    }
}

/// Alle vier Einheiten die naechste Stufe. Der Rest steht in `rudertipps`.
pub(crate) fn rudern_naechste(einheiten: i64) -> Tipp {
    let stufe = (einheiten.max(1) as usize - 1) / 4;
    Tipp {
        titel: "Vorschlag für die nächste Rudereinheit",
        text: RUDERN_NAECHSTE[stufe.min(RUDERN_NAECHSTE.len() - 1)].into(),
        begriffe: &["schlagzahl", "tempo500"],
        quelle: Some("C2-Einstieg"),
    }
}

pub(crate) fn harte_einheit(anteil_locker: Option<f64>) -> Option<Tipp> {
    let a = anteil_locker.filter(|a| *a < 0.3)?;
    Some(Tipp {
        titel: "Nach harten Einheiten locker weitermachen",
        text: format!(
            "Im lockeren Bereich warst du nur {} % der Zeit, das war also eine harte Einheit. Über die Woche gesehen sollten 70 bis 90 % der Ausdauerzeit locker sein. Plane die nächste Einheit ruhig.",
            de(a * 100.0, 0)
        ),
        begriffe: &["pulszonen", "locker"],
        quelle: Some("Stöggl 2015"),
    })
}

/// `drift`: Rueckgang der Meter je Herzschlag in der zweiten Haelfte, in Prozent.
pub fn laufen(drift: Option<f64>, anteil_locker: Option<f64>, hoehenmeter_je_km: f64) -> Vec<Tipp> {
    let mut t = Vec::new();
    if let Some(d) = drift.filter(|d| *d >= 3.0) {
        t.push(Tipp {
            titel: "Puls und Tempo über die Dauer",
            text: format!(
                "In der zweiten Hälfte kamst du je Herzschlag {} % weniger weit als in der ersten. Das passiert bei langen Läufen, bei Wärme oder wenn das Tempo am Anfang zu hoch war. Beginne den nächsten langen Lauf etwas ruhiger und vergleiche den Wert.",
                de(d, 0)
            ),
            begriffe: &["drift"],
            quelle: None,
        });
    }
    t.extend(harte_einheit(anteil_locker));
    if hoehenmeter_je_km >= 15.0 {
        t.push(Tipp {
            titel: "Bergauf nach Anstrengung laufen",
            text: "Bei 10 % Steigung kostet jeder Meter rund zwei Drittel mehr Energie als in der Ebene. Lauf bergauf nach Gefühl oder Puls und nicht nach Tempo. Das Tempo auf ebener Strecke umgerechnet zeigt dir, wie anstrengend ein Abschnitt wirklich war.".into(),
            begriffe: &["ebenes_tempo"],
            quelle: Some("Minetti 2002"),
        });
    }
    t
}

/// `vergleichbar`: ein Satz mit Gewicht ging in den Vergleich ein.
pub fn kraft(vergleichbar: bool, mit_gewicht: bool) -> Vec<Tipp> {
    if vergleichbar || !mit_gewicht {
        return Vec::new();
    }
    vec![Tipp {
        titel: "Fortschritt sichtbar machen",
        text: "Mach je Übung ab und zu einen Satz mit so viel Gewicht, dass höchstens zehn Wiederholungen gehen. Dann lässt sich deine Maximalkraft genauer schätzen.".into(),
        begriffe: &["maximalkraft"],
        quelle: Some("LeSuer 1997"),
    }]
}
