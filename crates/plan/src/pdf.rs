//! Kleiner PDF-Schreiber: A4, Helvetica, Text, Linien, Kaestchen. Mehr braucht der
//! Trainingsplan nicht, und eine Bibliothek braechte eigene Schriftdateien mit.

/// Breiten der Zeichen 32 bis 255 in WinAnsi, in Tausendstel der Schriftgroesse.
const NORMAL: [u16; 224] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584,
    584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278,
    278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500,
    500, 334, 260, 334, 584, 761, 556, 0, 222, 556, 333, 1000, 556, 556, 333, 1000, 667, 333, 1000, 0, 611, 0, 0, 222, 222, 333, 333, 350, 556, 1000, 333,
    1000, 500, 333, 944, 0, 500, 667, 278, 333, 556, 556, 556, 556, 260, 556, 333, 737, 370, 556, 584, 333, 737, 333, 400, 584, 333, 333, 333, 556, 537,
    278, 333, 333, 365, 556, 834, 834, 834, 611, 667, 667, 667, 667, 667, 667, 1000, 722, 667, 667, 667, 667, 278, 278, 278, 278, 722, 722, 778, 778, 778,
    778, 778, 584, 778, 722, 722, 722, 722, 667, 667, 611, 556, 556, 556, 556, 556, 556, 889, 500, 556, 556, 556, 556, 278, 278, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 584, 611, 556, 556, 556, 556, 500, 556, 500,
];
const FETT: [u16; 224] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584,
    584, 611, 975, 722, 722, 722, 722, 667, 611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 333,
    278, 333, 584, 556, 333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556, 278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556,
    500, 389, 280, 389, 584, 761, 556, 0, 278, 556, 500, 1000, 556, 556, 333, 1000, 667, 333, 1000, 0, 611, 0, 0, 278, 278, 500, 500, 350, 556, 1000, 333,
    1000, 556, 333, 944, 0, 500, 667, 278, 333, 556, 556, 556, 556, 280, 556, 333, 737, 370, 556, 584, 333, 737, 333, 400, 584, 333, 333, 333, 611, 556,
    278, 333, 333, 365, 556, 834, 834, 834, 611, 722, 722, 722, 722, 722, 722, 1000, 722, 667, 667, 667, 667, 278, 278, 278, 278, 722, 722, 778, 778, 778,
    778, 778, 584, 778, 722, 722, 722, 722, 667, 667, 611, 556, 556, 556, 556, 556, 556, 889, 556, 556, 556, 556, 556, 278, 278, 278, 278, 611, 611, 611,
    611, 611, 611, 611, 584, 611, 611, 611, 611, 611, 556, 611, 556,
];

/// WinAnsi. Was es dort nicht gibt, wird moeglichst sinnvoll ersetzt.
fn winansi(text: &str) -> Vec<u8> {
    let mut v = Vec::with_capacity(text.len());
    for c in text.chars() {
        match c {
            ' '..='~' | '\u{a1}'..='\u{ff}' => v.push(c as u32 as u8),
            '€' => v.push(0x80),
            '‚' => v.push(0x82),
            '„' => v.push(0x84),
            '…' => v.push(0x85),
            '‘' => v.push(0x91),
            '’' => v.push(0x92),
            '“' => v.push(0x93),
            '”' => v.push(0x94),
            '•' => v.push(0x95),
            '–' => v.push(0x96),
            '—' => v.push(0x97),
            '−' | '‑' => v.push(b'-'),
            '≥' => v.extend(b"mindestens "),
            '≤' => v.extend("höchstens ".chars().map(|c| c as u32 as u8)),
            c if c.is_whitespace() => v.push(b' '),
            _ => {}
        }
    }
    v
}

pub fn breite(text: &str, groesse: f64, fett: bool) -> f64 {
    let t = if fett { &FETT } else { &NORMAL };
    winansi(text).iter().map(|b| f64::from(t[usize::from(*b) - 32])).sum::<f64>() * groesse / 1000.0
}

/// Bricht an Leerzeichen um. Ein zu langes Wort wird geteilt.
pub fn umbrechen(text: &str, max: f64, groesse: f64, fett: bool) -> Vec<String> {
    let mut zeilen = vec![String::new()];
    for wort in text.split_whitespace() {
        let letzte = zeilen.last().cloned().unwrap_or_default();
        let neu = if letzte.is_empty() { wort.to_string() } else { format!("{letzte} {wort}") };
        if breite(&neu, groesse, fett) <= max {
            *zeilen.last_mut().expect("nie leer") = neu;
            continue;
        }
        if !letzte.is_empty() {
            zeilen.push(String::new());
        }
        for c in wort.chars() {
            let z = zeilen.last_mut().expect("nie leer");
            if !z.is_empty() && breite(&format!("{z}{c}"), groesse, fett) > max {
                zeilen.push(c.to_string());
            } else {
                z.push(c);
            }
        }
    }
    zeilen.retain(|z| !z.is_empty());
    zeilen
}

struct Seite {
    breit: f64,
    hoch: f64,
    inhalt: Vec<u8>,
}

/// y zaehlt von oben nach unten, wie auf dem Papier.
#[derive(Default)]
pub struct Pdf {
    seiten: Vec<Seite>,
}

pub const KURZ: f64 = 595.0;
pub const LANG: f64 = 842.0;

impl Pdf {
    pub fn seite(&mut self, quer: bool) {
        let (breit, hoch) = if quer { (LANG, KURZ) } else { (KURZ, LANG) };
        self.seiten.push(Seite { breit, hoch, inhalt: Vec::new() });
    }

    pub fn anzahl(&self) -> usize {
        self.seiten.len()
    }

    fn schreib(&mut self, f: impl FnOnce(f64) -> Vec<u8>) {
        if let Some(s) = self.seiten.last_mut() {
            let neu = f(s.hoch);
            s.inhalt.extend(neu);
        }
    }

    /// `grau` von 0 (schwarz) bis 1 (weiss), `y` ist die Grundlinie.
    pub fn text(&mut self, x: f64, y: f64, text: &str, groesse: f64, fett: bool, grau: f64) {
        self.schreib(|h| {
            let mut v = format!("BT {grau:.2} g /{} {groesse:.1} Tf {x:.1} {:.1} Td (", if fett { "F2" } else { "F1" }, h - y).into_bytes();
            for b in winansi(text) {
                if matches!(b, b'(' | b')' | b'\\') {
                    v.push(b'\\');
                }
                v.push(b);
            }
            v.extend(b") Tj ET\n");
            v
        });
    }

    pub fn linie(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, dick: f64, grau: f64) {
        self.schreib(|h| format!("{grau:.2} G {dick:.1} w {x1:.1} {:.1} m {x2:.1} {:.1} l S\n", h - y1, h - y2).into_bytes());
    }

    pub fn kasten(&mut self, x: f64, y: f64, b: f64, hoehe: f64, dick: f64, grau: f64) {
        self.schreib(|h| format!("{grau:.2} G {dick:.1} w {x:.1} {:.1} {b:.1} {hoehe:.1} re S\n", h - y - hoehe).into_bytes());
    }

    pub fn flaeche(&mut self, x: f64, y: f64, b: f64, hoehe: f64, rgb: [f64; 3]) {
        self.schreib(|h| format!("{:.2} {:.2} {:.2} rg {x:.1} {:.1} {b:.1} {hoehe:.1} re f\n", rgb[0], rgb[1], rgb[2], h - y - hoehe).into_bytes());
    }

    pub fn fertig(self, titel: &str) -> Vec<u8> {
        let n = self.seiten.len();
        let mut aus: Vec<u8> = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
        let mut orte = Vec::new();
        let mut objekt = |aus: &mut Vec<u8>, inhalt: &[u8]| {
            orte.push(aus.len());
            aus.extend(format!("{} 0 obj\n", orte.len()).bytes());
            aus.extend(inhalt);
            aus.extend(b"\nendobj\n");
        };
        // 1 Katalog, 2 Seitenbaum, 3 und 4 Schriften, 5 Titel, dann je Seite zwei.
        objekt(&mut aus, b"<< /Type /Catalog /Pages 2 0 R /Lang (de-DE) >>");
        let kinder: Vec<String> = (0..n).map(|i| format!("{} 0 R", 6 + 2 * i)).collect();
        objekt(&mut aus, format!("<< /Type /Pages /Count {n} /Kids [{}] >>", kinder.join(" ")).as_bytes());
        for f in ["Helvetica", "Helvetica-Bold"] {
            objekt(&mut aus, format!("<< /Type /Font /Subtype /Type1 /BaseFont /{f} /Encoding /WinAnsiEncoding >>").as_bytes());
        }
        let titel: String = std::iter::once(0xfeff).chain(titel.encode_utf16()).map(|u| format!("{u:04X}")).collect();
        objekt(&mut aus, format!("<< /Title <{titel}> /Creator (Sportpult) >>").as_bytes());
        for (i, s) in self.seiten.iter().enumerate() {
            objekt(&mut aus, format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {} 0 R >>", s.breit, s.hoch, 7 + 2 * i).as_bytes());
            let mut strom = format!("<< /Length {} >>\nstream\n", s.inhalt.len()).into_bytes();
            strom.extend(&s.inhalt);
            strom.extend(b"\nendstream");
            objekt(&mut aus, &strom);
        }
        let start = aus.len();
        aus.extend(format!("xref\n0 {}\n0000000000 65535 f \n", orte.len() + 1).bytes());
        for o in &orte {
            aus.extend(format!("{o:010} 00000 n \n").bytes());
        }
        aus.extend(format!("trailer\n<< /Size {} /Root 1 0 R /Info 5 0 R >>\nstartxref\n{start}\n%%EOF\n", orte.len() + 1).bytes());
        aus
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn umbruch_und_breite() {
        assert_eq!(breite("ab", 10.0, false), 11.12);
        assert_eq!(umbrechen("eins zwei drei", breite("eins zwei", 10.0, false), 10.0, false), ["eins zwei", "drei"]);
        assert!(umbrechen("Donaudampfschifffahrt", 30.0, 10.0, false).iter().all(|z| breite(z, 10.0, false) <= 30.0));
        assert!(umbrechen("", 10.0, 10.0, false).is_empty());
    }

    #[test]
    fn verweise_stimmen() {
        let mut p = Pdf::default();
        p.seite(false);
        p.text(10.0, 10.0, "Übung (schwer) 💪", 10.0, false, 0.0);
        let d = p.fertig("Plan");
        let text: String = d.iter().map(|b| *b as char).collect();
        assert!(text.contains("(Übung \\(schwer\\) ) Tj"));
        for (i, z) in text.split("65535 f \n").nth(1).unwrap().lines().take(7).enumerate() {
            assert!(text[..].chars().skip(z[..10].parse().unwrap()).collect::<String>().starts_with(&format!("{} 0 obj", i + 1)));
        }
    }
}
