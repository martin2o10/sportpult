//! Zahlen und Aufzaehlungen fuer deutsche Saetze.

use chrono::{DateTime, Local, NaiveDate};

pub fn de(x: f64, stellen: usize) -> String {
    let s = format!("{x:.stellen$}").replace('.', ",");
    // Tausenderpunkt ab 10.000
    let (ganz, rest) = s.split_once(',').map_or((s.as_str(), ""), |(g, r)| (g, r));
    let (minus, ziffern) = ganz.strip_prefix('-').map_or(("", ganz), |z| ("-", z));
    let mut out = String::new();
    for (i, c) in ziffern.chars().enumerate() {
        if ziffern.len() > 4 && i > 0 && (ziffern.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    format!("{minus}{out}{}{rest}", if rest.is_empty() { "" } else { "," })
}

/// Hoechstens eine Nachkommastelle, ohne ",0": 60 kg, 62,5 kg.
pub fn kurz(x: f64) -> String {
    de(x, if (x * 10.0).round() % 10.0 == 0.0 { 0 } else { 1 })
}

pub fn km(m: f64) -> String {
    format!("{} km", de(m / 1000.0, 1))
}

/// Sekunden als m:ss, z. B. 300 -> "5:00".
pub fn mmss(s: f64) -> String {
    let s = s.round() as i64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Ergebniszeit: 24:10 oder 3:58:12.
pub fn zeit(s: f64) -> String {
    let s = s.round() as i64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Dauer in Worten: "45 Minuten", "1 Stunde und 20 Minuten".
pub fn dauer(s: f64) -> String {
    let min = (s / 60.0).round() as i64;
    let wort = |n: i64, ein: &str, viele: &str| format!("{n} {}", if n == 1 { ein } else { viele });
    match (min / 60, min % 60) {
        (0, m) => wort(m, "Minute", "Minuten"),
        (h, 0) => wort(h, "Stunde", "Stunden"),
        (h, m) => format!("{} und {}", wort(h, "Stunde", "Stunden"), wort(m, "Minute", "Minuten")),
    }
}

/// "A", "A und B", "A, B und C"
pub fn und(teile: &[String]) -> String {
    match teile {
        [] => String::new(),
        [a] => a.clone(),
        [vorn @ .., l] => format!("{} und {l}", vorn.join(", ")),
    }
}

/// Alter eines Datums: "vor 3 Wochen", "vor 2 Jahren".
pub fn vor(tage: i64) -> String {
    match tage {
        ..=0 => "heute".into(),
        1 => "gestern".into(),
        2..=13 => format!("vor {tage} Tagen"),
        14..=59 => format!("vor {} Wochen", tage / 7),
        60..=364 => format!("vor {} Monaten", (tage as f64 / 30.44).round() as i64),
        365..=729 => "vor über einem Jahr".into(),
        _ => format!("vor {} Jahren", tage / 365),
    }
}

pub fn ortstag(start: &str) -> Option<NaiveDate> {
    DateTime::parse_from_rfc3339(start).ok().map(|t| t.with_timezone(&Local).date_naive())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schreibweisen() {
        assert_eq!(kurz(60.0), "60");
        assert_eq!(kurz(62.5), "62,5");
        assert_eq!(de(12345.6, 0), "12.346");
        assert_eq!(de(-1234.5, 1), "-1234,5");
        assert_eq!(dauer(3600.0), "1 Stunde");
        assert_eq!(dauer(4860.0), "1 Stunde und 21 Minuten");
        assert_eq!(zeit(14292.0), "3:58:12");
        assert_eq!(und(&["a".into(), "b".into(), "c".into()]), "a, b und c");
        assert_eq!(vor(800), "vor 2 Jahren");
        assert_eq!(vor(21), "vor 3 Wochen");
    }
}
