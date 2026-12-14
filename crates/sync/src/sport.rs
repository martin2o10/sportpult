//! Zentrale Abbildung Quell-Sportart -> kanonische Sportart (Review P4a).
//! Alle Connectors nutzen sie; die Quell-Sportart bleibt im raw_payload erhalten.

use chrono::{DateTime, NaiveDateTime, Utc};

/// Flexibles Zeit-Parsing: RFC 3339 oder Garmin/Concept2-Format
/// "YYYY-MM-DD HH:MM:SS" (dann als UTC behandelt, siehe TODO in concept2.rs).
/// Liefert None bei unlesbarer Zeit; Aufrufer zaehlt invalid und ueberspringt.
pub fn parse_time(s: &str) -> Option<DateTime<Utc>> {
    if let Ok(d) = DateTime::parse_from_rfc3339(s) {
        return Some(d.with_timezone(&Utc));
    }
    NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
        .ok()
        .map(|ndt| ndt.and_utc())
}

/// Kanonische Sportart aus einem rohen Quell-Namen (Garmin typeKey, Strava
/// sport_type/type, Concept2 fest rowing). Kleinschreibung wird erwartet.
pub fn canonical_sport(raw: &str) -> &'static str {
    match raw.trim().to_lowercase().as_str() {
        "running" | "run" | "trailrun" | "trail_run" | "treadmill" => "running",
        "cycling" | "ride" | "virtualride" | "gravelride" | "ebikeride" | "mountainbiking"
        | "mountain_bike" | "handcycling" => "cycling",
        "rowing" | "indoor_rowing" | "erg" => "rowing",
        "strength_training" | "weightlifting" | "workout" | "crossfit" | "strength" => "strength",
        "swimming" | "open_water_swimming" | "openwaterswimming" => "swimming",
        "walking" | "walk" => "walking",
        "hiking" | "hike" => "hiking",
        _ => "other",
    }
}

#[cfg(test)]
mod tests {
    use super::canonical_sport;

    #[test]
    fn bekannte_abbildungen() {
        assert_eq!(canonical_sport("running"), "running");
        assert_eq!(canonical_sport("Run"), "running");
        assert_eq!(canonical_sport("TrailRun"), "running");
        assert_eq!(canonical_sport("Ride"), "cycling");
        assert_eq!(canonical_sport("indoor_rowing"), "rowing");
        assert_eq!(canonical_sport("rowing"), "rowing");
        assert_eq!(canonical_sport("strength_training"), "strength");
        assert_eq!(canonical_sport("unbekannt"), "other");
    }
}
