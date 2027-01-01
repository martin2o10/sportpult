//! Ortssuche ohne Internet fuer Deutschland, Oesterreich, die Schweiz,
//! Liechtenstein und Luxemburg. Daten: GeoNames (CC BY 4.0), siehe werkzeuge/plz.py.

use std::collections::BTreeMap;
use std::io::Read;

use crate::wetter::Ort;

const DATEN: &[u8] = include_bytes!("../daten/orte.tsv.gz");
pub const LAENDER: [&str; 5] = ["DE", "AT", "CH", "LI", "LU"];
pub const HOECHSTENS: usize = 20;

/// Kleinschreibung, Umlaute ausgeschrieben, "St." als "Sankt".
fn einfach(text: &str) -> String {
    let mut t = String::new();
    for c in text.to_lowercase().chars() {
        match c {
            'ä' => t.push_str("ae"),
            'ö' => t.push_str("oe"),
            'ü' => t.push_str("ue"),
            'ß' => t.push_str("ss"),
            'é' | 'è' | 'ê' | 'ë' => t.push('e'),
            'â' | 'à' => t.push('a'),
            'ô' => t.push('o'),
            c if c.is_alphanumeric() => t.push(c),
            _ => t.push(' '),
        }
    }
    t.split_whitespace().map(|w| if w == "st" { "sankt" } else { w }).collect::<Vec<_>>().join(" ")
}

/// Sucht nach Postleitzahl, Ort oder beidem. Der Name darf auch nur der Anfang
/// sein. Mit vielen Treffern ist das Ergebnis laenger als HOECHSTENS um eins.
pub fn suche(land: &str, text: &str) -> Vec<Ort> {
    let gesucht = einfach(text);
    let (zahlen, worte): (Vec<&str>, Vec<&str>) = gesucht.split(' ').filter(|w| !w.is_empty() && !matches!(*w, "d" | "a" | "ch" | "l" | "fl")).partition(|w| w.chars().all(|c| c.is_ascii_digit()));
    let (plz, name) = (zahlen.first().copied().unwrap_or_default(), worte.join(" "));
    if plz.is_empty() && name.chars().count() < 2 {
        return Vec::new();
    }
    let mut alles = String::new();
    if flate2::read::GzDecoder::new(DATEN).read_to_string(&mut alles).is_err() {
        return Vec::new();
    }
    // Ein Ort mit mehreren Postleitzahlen erscheint nur einmal.
    let mut gefunden: BTreeMap<(u8, String, String, String), Vec<(String, f64, f64)>> = BTreeMap::new();
    for z in alles.lines().filter(|z| z.starts_with(land)) {
        let f: Vec<&str> = z.split('\t').collect();
        let [_, p, ort, kreis, region, lat, lon] = f[..] else { continue };
        if !p.starts_with(plz) {
            continue;
        }
        let o = einfach(ort);
        let rang = if name.is_empty() || o == name {
            0
        } else if o.starts_with(&name) {
            1
        } else if o.contains(&format!(" {name}")) {
            2
        } else {
            continue;
        };
        let (Ok(lat), Ok(lon)) = (lat.parse(), lon.parse()) else { continue };
        gefunden.entry((rang, ort.into(), region.into(), kreis.into())).or_default().push((p.into(), lat, lon));
    }
    gefunden
        .into_iter()
        .take(HOECHSTENS + 1)
        .map(|((_, name, region, kreis), v)| {
            let mitte = |w: fn(&(String, f64, f64)) -> f64| (v.iter().map(w).sum::<f64>() / v.len() as f64 * 10.0).round() / 10.0;
            let eine = v.iter().all(|x| x.0 == v[0].0);
            let region = if region == name || region == kreis { String::new() } else { region };
            Ort { plz: if eine { v[0].0.clone() } else { String::new() }, name, region: [kreis, region].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", "), lat: mitte(|x| x.1), lon: mitte(|x| x.2) }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn findet_postleitzahl_und_namen() {
        let o = suche("DE", "26121");
        assert_eq!((o.len(), o[0].plz.as_str(), o[0].name.as_str(), o[0].lat, o[0].lon), (1, "26121", "Oldenburg", 53.2, 8.2), "{o:?}");
        assert_eq!(suche("DE", "D-26121 Oldenburg")[0], o[0]);
        assert!(suche("AT", "26121").is_empty() && suche("DE", "26121 München").is_empty());
        assert!(suche("AT", "6020").iter().any(|o| o.name == "Innsbruck"));
        assert!(suche("CH", "8001").iter().any(|o| o.name == "Zürich") && suche("LI", "9490")[0].name == "Vaduz" && !suche("LU", "1111").is_empty());
    }

    #[test]
    fn gleiche_namen_lassen_sich_unterscheiden() {
        let o = suche("DE", "neustadt");
        assert!(o.len() > 5);
        let texte: std::collections::BTreeSet<_> = o.iter().map(|o| (&o.name, &o.region)).collect();
        assert_eq!(texte.len(), o.len());
        // Viele Postleitzahlen, ein Ort.
        let m = suche("DE", "Muenchen");
        assert!(m[0].name == "München" && m[0].plz.is_empty() && m[0].lat == 48.1 || m[0].lat == 48.2, "{:?}", m[0]);
        assert_eq!(m.iter().filter(|o| o.name == "München").count(), 1);
        assert!(suche("DE", "St. Peter-Ording")[0].name.contains("Peter-Ording"));
        assert!(suche("DE", "a").is_empty() && suche("DE", "").is_empty() && suche("DE", "xqzw").is_empty());
        assert_eq!(suche("DE", "ba").len(), HOECHSTENS + 1);
    }
}
