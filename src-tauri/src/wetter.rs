//! Vorhersage fuer Einheiten draussen. Aus, bis ein Ort eingetragen ist. Abfrage
//! in Rust, weil die Oberflaeche keine fremden Server erreichen darf.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sportpult_connectors::http::UreqClient;
use sportpult_connectors::orte;
use sportpult_connectors::wetter::{self, Ort, Stunde};
use sportpult_plan::{hitze, kalender};
use tauri::AppHandle;

use crate::{app_meta_get, app_meta_set, heute, state_conn};

const ORT: &str = "wetter_ort";
const DATEN: &str = "wetter_daten";

#[derive(Serialize, Deserialize)]
struct Gespeichert {
    geholt: DateTime<Utc>,
    stunden: Vec<Stunde>,
}

/// Orte zu Postleitzahl oder Name. Fuer `country` aus orte.rs ohne Internet,
/// sonst (leer) fragt die App Open-Meteo nach dem Namen.
#[tauri::command]
pub async fn weather_search(country: String, text: String) -> Result<Vec<Ort>, String> {
    let name = text;
    if name.trim().chars().count() < 2 {
        return Err("Bitte gib eine Postleitzahl oder einen Ort ein.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        if orte::LAENDER.contains(&country.as_str()) {
            return Ok(orte::suche(&country, &name));
        }
        wetter::orte(&UreqClient::new(), &name).map_err(|_| "Die Ortssuche ist gerade nicht erreichbar. Bitte versuch es später noch einmal.".to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Ohne Ort ist das Wetter aus.
#[tauri::command]
pub fn weather_set(app: AppHandle, place: Option<Ort>) -> Result<(), String> {
    let conn = state_conn(&app)?;
    conn.execute("DELETE FROM app_meta WHERE key IN (?1, ?2)", [ORT, DATEN]).map_err(|e| e.to_string())?;
    if let Some(o) = place {
        app_meta_set(&conn, ORT, &serde_json::to_string(&o).map_err(|e| e.to_string())?);
    }
    Ok(())
}

/// Ort und Rat je Einheit der naechsten sieben Tage. Hoechstens alle drei
/// Stunden eine Abfrage, ohne Internet gilt die letzte einen Tag lang weiter.
#[tauri::command]
pub async fn weather_get(app: AppHandle) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (ort, alt) = {
            let conn = state_conn(&app)?;
            let Some(ort) = app_meta_get(&conn, ORT).and_then(|j| serde_json::from_str::<Ort>(&j).ok()) else {
                return Ok(json!({"ort": null, "raten": []}));
            };
            (ort, app_meta_get(&conn, DATEN).and_then(|j| serde_json::from_str::<Gespeichert>(&j).ok()))
        };
        let alter = alt.as_ref().map(|a| Utc::now() - a.geholt);
        let (daten, fehler) = if alter.is_some_and(|a| a < Duration::hours(3)) {
            (alt, false)
        } else {
            match wetter::vorhersage(&UreqClient::new(), &ort) {
                Ok(stunden) => {
                    let g = Gespeichert { geholt: Utc::now(), stunden };
                    if let Ok(j) = serde_json::to_string(&g) {
                        app_meta_set(&*state_conn(&app)?, DATEN, &j);
                    }
                    (Some(g), false)
                }
                Err(_) => (alt.filter(|_| alter.is_some_and(|a| a < Duration::hours(24))), true),
            }
        };
        let stunden: Vec<_> = daten.iter().flat_map(|d| &d.stunden).map(|s| (s.zeit, s.grad)).collect();
        let (g, _) = kalender::zeitraum_am(&*state_conn(&app)?, heute() - Duration::days(6), heute() + Duration::days(12), heute()).map_err(|e| e.to_string())?;
        Ok(json!({"ort": ort, "raten": hitze::raten(&g, &stunden), "fehler": fehler, "geholt": daten.map(|d| d.geholt)}))
    })
    .await
    .map_err(|e| e.to_string())?
}
