//! Deutsche Namen fuer Sportarten. Grundlage ist die genaue Bezeichnung der
//! Quelle (Garmin typeKey, Strava sport_type), sonst die grobe Einteilung.
//! Unbekannte Sportarten behalten den Namen der Quelle.

/// Kleinschreibung ohne Garmins Versionsanhaengsel ("_v2", "_ws").
pub fn normiert(roh: &str) -> String {
    let s = roh.trim().to_lowercase();
    s.strip_suffix("_v2").or(s.strip_suffix("_ws")).unwrap_or(&s).to_string()
}

pub fn bezeichnung(sport_type: &str, source_sport: Option<&str>) -> String {
    let genau = source_sport.map(normiert).filter(|s| !s.is_empty());
    let name = match genau.as_deref().unwrap_or(sport_type) {
        "running" | "run" | "street_running" => "Laufen",
        "trail_running" | "trailrun" | "trail_run" => "Trailrunning",
        "treadmill_running" | "treadmill" | "indoor_running" => "Laufband",
        "track_running" => "Bahnlauf",
        "ultra_run" => "Ultralauf",
        "virtual_run" | "virtualrun" => "Virtueller Lauf",
        "cycling" | "ride" => "Radfahren",
        "gravel_cycling" | "unbound_gravel_cycling" | "gravelride" => "Gravel",
        "road_biking" | "road_cycling" => "Rennrad",
        "mountain_biking" | "mountainbikeride" | "enduro_mtb" | "downhill_biking" => "Mountainbike",
        "e_bike_fitness" | "ebikeride" => "E-Bike",
        "e_bike_mountain" | "e_enduro_mtb" | "emountainbikeride" => "E-Mountainbike",
        "indoor_cycling" | "indoor_bike" | "virtual_ride" | "virtualride" => "Rollentrainer",
        "bikeerg" => "BikeErg",
        "indoor_rowing" | "erg" => "Rudern (Ergometer)",
        "rowing" => "Rudern",
        "skierg" => "SkiErg",
        "strength_training" | "strength" | "weighttraining" => "Krafttraining",
        "yoga" => "Yoga",
        "pilates" => "Pilates",
        "mobility" => "Mobility",
        "stand_up_paddleboarding" | "standuppaddling" | "sup" => "SUP",
        "swimming" | "swim" => "Schwimmen",
        "lap_swimming" => "Bahnschwimmen",
        "open_water_swimming" => "Freiwasser",
        "walking" | "walk" | "casual_walking" | "speed_walking" => "Gehen",
        "hiking" | "hike" => "Wandern",
        "hiit" => "HIIT",
        "indoor_cardio" | "cardio_training" => "Cardio",
        "other" | "uncategorized" => "Sonstiges",
        roh => return lesbar(roh),
    };
    name.to_string()
}

/// "rock_climbing" -> "Rock Climbing"
pub fn lesbar(roh: &str) -> String {
    roh.split(['_', ' '])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::bezeichnung;

    #[test]
    fn genaue_sportart_geht_vor_und_unbekanntes_behaelt_seinen_namen() {
        assert_eq!(bezeichnung("cycling", Some("gravel_cycling")), "Gravel");
        assert_eq!(bezeichnung("cycling", Some("road_biking")), "Rennrad");
        assert_eq!(bezeichnung("cycling", Some("mountain_biking")), "Mountainbike");
        assert_eq!(bezeichnung("sup", Some("stand_up_paddleboarding_v2")), "SUP");
        assert_eq!(bezeichnung("yoga", Some("yoga")), "Yoga");
        assert_eq!(bezeichnung("other", Some("rock_climbing")), "Rock Climbing");
        assert_eq!(bezeichnung("running", None), "Laufen");
    }
}
