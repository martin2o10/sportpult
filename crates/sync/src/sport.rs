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
    ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%dT%H:%M:%S%.f"]
        .iter()
        .find_map(|f| NaiveDateTime::parse_from_str(s, f).ok())
        .map(|ndt| ndt.and_utc())
}

/// Kanonische Sportart aus einem rohen Quell-Namen (Garmin typeKey, Strava
/// sport_type/type, Concept2 fest rowing). Kleinschreibung wird erwartet.
pub fn canonical_sport(raw: &str) -> &'static str {
    match sportpult_core::sportart::normiert(raw).as_str() {
        "running" | "run" | "trailrun" | "trail_run" | "treadmill" | "trail_running"
        | "treadmill_running" | "indoor_running" | "street_running" | "track_running"
        | "virtual_run" | "virtualrun" | "ultra_run" | "obstacle_run" => "running",
        "cycling" | "ride" | "virtualride" | "gravelride" | "ebikeride" | "mountainbiking"
        | "mountain_bike" | "handcycling" | "road_biking" | "gravel_cycling"
        | "mountain_biking" | "indoor_cycling" | "virtual_ride" | "e_bike_fitness"
        | "e_bike_mountain" | "cyclocross" | "recumbent_cycling"
        | "road_cycling" | "unbound_gravel_cycling" | "enduro_mtb" | "e_enduro_mtb" | "downhill_biking"
        | "track_cycling" | "indoor_bike" | "hand_cycling" | "bmx" | "mountainbikeride" => "cycling",
        "rowing" | "indoor_rowing" | "erg" => "rowing",
        "strength_training" | "weightlifting" | "workout" | "crossfit" | "strength" => "strength",
        "swimming" | "open_water_swimming" | "lap_swimming" | "openwaterswimming" => "swimming",
        "walking" | "walk" | "casual_walking" | "speed_walking" | "indoor_walking" => "walking",
        "hiking" | "hike" => "hiking",
        "yoga" => "yoga",
        "stand_up_paddleboarding" | "standuppaddling" | "sup" => "sup",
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
        // Garmin-typeKeys mit Untersportart
        assert_eq!(canonical_sport("trail_running"), "running");
        assert_eq!(canonical_sport("treadmill_running"), "running");
        assert_eq!(canonical_sport("gravel_cycling"), "cycling");
        assert_eq!(canonical_sport("road_biking"), "cycling");
        assert_eq!(canonical_sport("yoga"), "yoga");
        assert_eq!(canonical_sport("stand_up_paddleboarding_v2"), "sup");
        assert_eq!(canonical_sport("unbekannt"), "other");
    }
}
