//! Trainingsplan als PDF, ausgefuellte Blaetter zurueck in die App und der
//! Jahresrueckblick.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sportpult_analysis::{eigen, rueckblick, AnalysisEngine};
use sportpult_plan::zettel::{self, Fund};
use sportpult_plan::{blatt, claude, kalender};
use sportpult_sync::eigene::{self, Eigene, Saetze};
use tauri::AppHandle;

use crate::{eigene_verbindung, heute, secret_value, state_conn};

fn e2s(e: impl std::fmt::Display) -> String {
    e.to_string()
}

async fn im_hintergrund<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(e2s)?
}

/// Speichert die naechsten vier Wochen als PDF und oeffnet die Datei.
#[tauri::command]
pub async fn plan_pdf(app: AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    use tauri_plugin_opener::OpenerExt;
    im_hintergrund(move || {
        let pdf = blatt::erstellen(&*state_conn(&app)?, heute()).map_err(e2s)?;
        let Some(ziel) = app.dialog().file().set_title("Trainingsplan speichern").set_file_name(blatt::dateiname(heute())).add_filter("PDF-Datei", &["pdf"]).blocking_save_file() else {
            return Ok(None);
        };
        let ziel = ziel.into_path().map_err(e2s)?;
        std::fs::write(&ziel, pdf).map_err(|_| "Die Datei ließ sich nicht speichern. Ist sie noch in einem anderen Programm offen?".to_string())?;
        let pfad = ziel.display().to_string();
        let _ = app.opener().open_path(&pfad, None::<&str>);
        Ok(Some(pfad))
    })
    .await
}

#[tauri::command]
pub fn sheet_prompt(app: AppHandle) -> Result<String, String> {
    zettel::auftrag(&*state_conn(&app)?, heute()).map_err(e2s)
}

#[tauri::command]
pub fn sheet_read(app: AppHandle, content: String) -> Result<Value, String> {
    let (funde, fehler) = zettel::lesen(&*state_conn(&app)?, &content, heute()).map_err(e2s)?;
    Ok(json!({"funde": funde, "fehler": fehler}))
}

/// Liest das Foto direkt mit der KI, nur mit eigenem Key und auf Knopfdruck.
#[tauri::command]
pub async fn sheet_photo(app: AppHandle, jpeg_base64: String) -> Result<Value, String> {
    let key = secret_value(&app, "anthropic_api_key")?;
    let auftrag = sheet_prompt(app.clone())?;
    let client = anthropic::Client::new(key).map_err(e2s)?;
    let antwort = claude::foto_lesen(&client, &auftrag, jpeg_base64).await.map_err(e2s)?;
    sheet_read(app, antwort)
}

/// Was sheet_save geaendert hat, damit sheet_undo es zuruecknehmen kann.
#[derive(Default, Serialize, Deserialize)]
pub struct Gespeichert {
    neu: Vec<i64>,
    vorher: Vec<(i64, eigen::Eigen)>,
}

/// Traegt die bestaetigten Blaetter ein, alle oder keins.
#[tauri::command]
pub async fn sheet_save(app: AppHandle, sheets: Vec<Fund>) -> Result<Gespeichert, String> {
    im_hintergrund(move || {
        let conn = eigene_verbindung(&app)?;
        let tx = conn.unchecked_transaction().map_err(e2s)?;
        let mut g = Gespeichert::default();
        for f in sheets {
            if let Some(id) = f.activity_id {
                let alt = eigen::laden(&tx, id).map_err(e2s)?;
                let mut neu = alt.clone();
                let dazu = f.blatt.notizen(true);
                let bisher = neu.notiz.clone().unwrap_or_default();
                // Dasselbe Blatt zweimal einlesen verdoppelt nichts.
                if !dazu.is_empty() && !bisher.contains(&dazu) {
                    neu.notiz = Some(if bisher.is_empty() { dazu } else { format!("{bisher}\n{dazu}") });
                }
                neu.empfinden = neu.empfinden.or(f.blatt.empfinden);
                eigen::speichern(&tx, id, &neu).map_err(e2s)?;
                g.vorher.push((id, alt));
                continue;
            }
            let b = &f.blatt;
            let uebungen = b.uebungen.iter().filter(|u| u.wiederholungen.is_some() || u.sekunden.is_some() || u.gewicht_kg.is_some());
            let e = Eigene {
                art: f.sport.clone(),
                datum: f.datum,
                dauer_min: b.dauer_min.unwrap_or_default(),
                empfinden: b.empfinden.clone(),
                distanz_m: b.strecke_km.map(|k| (k * 1000.0).round()),
                notiz: Some(b.notizen(false)),
                uebungen: uebungen.map(|u| Saetze { uebung: u.name.clone(), saetze: u.saetze.unwrap_or(1), wiederholungen: u.wiederholungen, sekunden: u.sekunden, kg: u.gewicht_kg }).collect(),
                ..Default::default()
            };
            let id = eigene::speichern(&tx, &e, chrono::Local::now()).map_err(|e| format!("„{}“: {e}", f.titel))?;
            kalender::zuordnen(&tx, b.nr, Some(id), false).map_err(e2s)?;
            g.neu.push(id);
        }
        tx.commit().map_err(e2s)?;
        AnalysisEngine::new(&conn).analyze_still(&g.neu, chrono::Utc::now()).map_err(e2s)?;
        Ok(g)
    })
    .await
}

#[tauri::command]
pub fn sheet_undo(app: AppHandle, saved: Gespeichert) -> Result<(), String> {
    let conn = state_conn(&app)?;
    for id in saved.neu {
        eigene::loeschen(&conn, id).map_err(e2s)?;
    }
    for (id, alt) in saved.vorher {
        eigen::speichern(&conn, id, &alt).map_err(e2s)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn years_overview(app: AppHandle) -> Result<Vec<rueckblick::Jahr>, String> {
    im_hintergrund(move || rueckblick::jahre(&eigene_verbindung(&app)?, heute()).map_err(e2s)).await
}
