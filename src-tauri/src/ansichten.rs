//! Aktivitaetsseite, Analyse, Wettkampfstrecke, Kalender und Updates.

use std::path::Path;

use serde_json::{json, Value};
use sportpult_analysis::{dateien, eigen, einzel, evaluators, plausibel, renntag, zustand, AnalysisEngine};
use sportpult_core::rusqlite::Connection;
use sportpult_plan::{kalender, profil};
use sportpult_sync::eigene;
use sportpult_verlauf::{lesen, Verlauf};
use tauri::{AppHandle, Emitter, Manager};

use crate::{app_meta_get, app_meta_set, daten_ordner, eigene_verbindung, sicherung, state_conn, AppState};

fn e2s(e: impl std::fmt::Display) -> String {
    e.to_string()
}

async fn im_hintergrund<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(e2s)?
}

// --- Hintergrund ---------------------------------------------------------------

/// Bringt Gespeichertes auf den Stand dieser Version: Uebungsnamen und die
/// Texte vorhandener Bewertungen. Braucht kein Netz.
pub fn nach_update(app: &AppHandle) {
    let state = app.state::<AppState>();
    let _nur_einer = state.sync_lock.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(conn) = eigene_verbindung(app) else { return };
    let namen = sportpult_sync::engine::uebungen_angleichen(&conn).unwrap_or(0);
    let rennen = sportpult_sync::engine::wettkaempfe_uebernehmen(&conn).unwrap_or_default();
    if !rennen.is_empty() {
        let bewertet: Vec<i64> = rennen.into_iter().filter(|id| conn.query_row("SELECT 1 FROM activity_analysis WHERE activity_id = ?1", [id], |_| Ok(())).is_ok()).collect();
        let _ = AnalysisEngine::new(&conn).analyze_still(&bewertet, chrono::Utc::now());
        let _ = app.emit("zusammengefuehrt", ());
    }
    let fraglich = plausibel::pruefen(&conn).unwrap_or_default();
    let fassung = evaluators::FASSUNG.to_string();
    if app_meta_get(&conn, "bewertung_fassung").as_deref() == Some(fassung.as_str()) && namen == 0 {
        if !fraglich.is_empty() {
            if let Ok(ids) = plausibel::betroffen(&conn, &fraglich) {
                let _ = AnalysisEngine::new(&conn).analyze_still(&ids, chrono::Utc::now());
            }
            let _ = app.emit("zusammengefuehrt", ());
        }
        return;
    }
    if neu_bewerten(&conn, None).is_ok() {
        app_meta_set(&conn, "bewertung_fassung", &fassung);
        let _ = app.emit("zusammengefuehrt", ());
    }
}

/// Formuliert vorhandene Bewertungen neu, ohne Benachrichtigung. Mit `quellen`
/// nur die Aktivitaeten zu diesen Dateien.
fn neu_bewerten(conn: &Connection, quellen: Option<&[dateien::Offen]>) -> Result<(), String> {
    let mut ids: Vec<i64> = Vec::new();
    match quellen {
        None => {
            let mut stmt = conn.prepare("SELECT DISTINCT activity_id FROM activity_analysis WHERE superseded_by IS NULL").map_err(e2s)?;
            for id in stmt.query_map([], |r| r.get(0)).map_err(e2s)? {
                ids.push(id.map_err(e2s)?);
            }
        }
        Some(q) => {
            let mut stmt = conn
                .prepare(
                    "SELECT x.activity_id FROM activity_analysis x JOIN activity_source_link l ON l.activity_id = x.activity_id
                     WHERE x.superseded_by IS NULL AND l.source = ?1 AND l.external_id = ?2",
                )
                .map_err(e2s)?;
            for o in q {
                for id in stmt.query_map([&o.source, &o.external_id], |r| r.get(0)).map_err(e2s)? {
                    ids.push(id.map_err(e2s)?);
                }
            }
        }
    }
    AnalysisEngine::new(conn).analyze_still(&ids, chrono::Utc::now()).map(|_| ()).map_err(e2s)
}

/// Rechnet neue Originaldateien aus. Gelesen wird ohne Sperre, damit weder
/// Abgleich noch Oberflaeche warten.
pub fn dateien_auswerten(app: &AppHandle) {
    let (Ok(conn), Ok(ordner)) = (eigene_verbindung(app), daten_ordner(app)) else { return };
    let basis = ordner.join(sicherung::ORIGINALE);
    let mut fertig = Vec::new();
    while let Ok(offen) = dateien::offene(&conn, 20) {
        if offen.is_empty() {
            break;
        }
        for o in offen {
            // Eine kaputte Datei darf den Hintergrund nicht beenden.
            let r = std::panic::catch_unwind(|| laden(&basis, &o.path).map(|v| dateien::auswerten(&v, o.laufen)))
                .unwrap_or_else(|_| Err("Datei nicht lesbar".into()));
            if dateien::speichern(&conn, &o, &r).is_err() {
                return;
            }
            fertig.push(o);
        }
    }
    if !fertig.is_empty() {
        let _ = neu_bewerten(&conn, Some(&fertig));
        let _ = app.emit("dateien", json!({"neu": fertig.len()}));
    }
}

fn laden(basis: &Path, pfad: &str) -> Result<Verlauf, String> {
    let bytes = std::fs::read(basis.join(pfad)).map_err(e2s)?;
    lesen::aus_zip(&bytes).map_err(e2s)
}

// --- Aktivitaet und Analyse ----------------------------------------------------

/// Alles fuer die Seite einer Aktivitaet. Ohne Originaldatei fehlen nur die Verlaeufe.
#[tauri::command]
pub async fn activity_detail(app: AppHandle, id: i64) -> Result<Option<Value>, String> {
    im_hintergrund(move || {
        let conn = eigene_verbindung(&app)?;
        let basis = daten_ordner(&app)?.join(sicherung::ORIGINALE);
        let datei = dateien::pfad(&conn, id).map_err(e2s)?.and_then(|p| laden(&basis, &p).ok());
        einzel::ansicht(&conn, id, datei.as_ref(), chrono::Utc::now()).map_err(e2s)
    })
    .await
}

/// Werte, bei denen die App nachfragt. Mit `id` alle zu dieser Aktivitaet.
#[tauri::command]
pub async fn doubts_list(app: AppHandle, id: Option<i64>) -> Result<Vec<Value>, String> {
    im_hintergrund(move || plausibel::liste(&eigene_verbindung(&app)?, id).map_err(e2s)).await
}

#[tauri::command]
pub async fn doubt_answer(app: AppHandle, ids: Vec<i64>, answer: String, value: Option<f64>) -> Result<(), String> {
    im_hintergrund(move || {
        let conn = eigene_verbindung(&app)?;
        let anders = plausibel::antworten(&conn, &ids, &answer, value).map_err(e2s)?;
        let ids = plausibel::betroffen(&conn, &anders).map_err(e2s)?;
        AnalysisEngine::new(&conn).analyze_still(&ids, chrono::Utc::now()).map(|_| ()).map_err(e2s)
    })
    .await
}

/// Gefuehl, Notiz und Wettkampf-Angaben speichern. Die Bewertung wird neu
/// geschrieben, weil die offizielle Zeit darin vorkommt.
#[tauri::command]
pub async fn activity_own_save(app: AppHandle, id: i64, own: eigen::Eigen) -> Result<(), String> {
    im_hintergrund(move || {
        let conn = eigene_verbindung(&app)?;
        let vorher = eigen::laden(&conn, id).map_err(e2s)?;
        eigen::speichern(&conn, id, &own).map_err(e2s)?;
        if (vorher.wettkampf, vorher.offiziell_m, vorher.offiziell_s) != (own.wettkampf, own.offiziell_m, own.offiziell_s) {
            AnalysisEngine::new(&conn).analyze_still(&[id], chrono::Utc::now()).map_err(e2s)?;
        }
        Ok(())
    })
    .await
}

// --- Ohne Uhr: Aktivitaeten selbst eintragen -------------------------------------

#[tauri::command]
pub fn activity_manual_get(app: AppHandle, id: i64) -> Result<Option<eigene::Eigene>, String> {
    eigene::laden(&*state_conn(&app)?, id).map_err(e2s)
}

/// Legt an oder aendert. Mit `plan` ist damit diese geplante Einheit erledigt.
#[tauri::command]
pub async fn activity_manual_save(app: AppHandle, entry: eigene::Eigene, plan: Option<i64>) -> Result<i64, String> {
    im_hintergrund(move || {
        let conn = eigene_verbindung(&app)?;
        let tx = conn.unchecked_transaction().map_err(e2s)?;
        let id = eigene::speichern(&tx, &entry, chrono::Local::now()).map_err(e2s)?;
        if let Some(plan) = plan {
            kalender::zuordnen(&tx, plan, Some(id), false).map_err(e2s)?;
        }
        tx.commit().map_err(e2s)?;
        plausibel::pruefen(&conn).map_err(e2s)?;
        AnalysisEngine::new(&conn).analyze_still(&[id], chrono::Utc::now()).map_err(e2s)?;
        Ok(id)
    })
    .await
}

#[tauri::command]
pub fn activity_manual_delete(app: AppHandle, id: i64) -> Result<(), String> {
    eigene::loeschen(&*state_conn(&app)?, id).map_err(e2s)
}

#[tauri::command]
pub fn watchless_get(app: AppHandle) -> Result<bool, String> {
    profil::ohne_uhr(&*state_conn(&app)?).map_err(e2s)
}

#[tauri::command]
pub fn watchless_set(app: AppHandle, on: bool) -> Result<(), String> {
    profil::ohne_uhr_setzen(&*state_conn(&app)?, on).map_err(e2s)
}

#[tauri::command]
pub async fn analysis_overview(app: AppHandle) -> Result<Value, String> {
    im_hintergrund(move || zustand::ansicht(&eigene_verbindung(&app)?, chrono::Utc::now()).map_err(e2s)).await
}

// --- Wettkampfstrecke ------------------------------------------------------------

#[tauri::command]
pub fn goal_route(app: AppHandle, goal_id: i64) -> Result<Option<Value>, String> {
    renntag::ansicht(&*state_conn(&app)?, goal_id, chrono::Utc::now()).map_err(e2s)
}

const MAX_GPX: u64 = 50 * 1024 * 1024;

/// Laesst eine GPX-Datei waehlen und legt sie zum Ziel. false bei Abbruch.
#[tauri::command]
pub async fn goal_route_choose(app: AppHandle, goal_id: i64) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    im_hintergrund(move || {
        let Some(pfad) = app.dialog().file().set_title("Strecke auswählen").add_filter("GPX-Datei", &["gpx"]).blocking_pick_file() else {
            return Ok(false);
        };
        let pfad = pfad.into_path().map_err(e2s)?;
        if std::fs::metadata(&pfad).map_err(e2s)?.len() > MAX_GPX {
            return Err("Die Datei ist zu groß für eine Strecke".into());
        }
        let bytes = std::fs::read(&pfad).map_err(e2s)?;
        let name = pfad.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        renntag::speichern(&*state_conn(&app)?, goal_id, &name, &String::from_utf8_lossy(&bytes)).map_err(e2s)?;
        Ok(true)
    })
    .await
}

#[tauri::command]
pub fn goal_route_remove(app: AppHandle, goal_id: i64) -> Result<(), String> {
    renntag::entfernen(&*state_conn(&app)?, goal_id).map_err(e2s)
}

// --- Kalender --------------------------------------------------------------------

#[tauri::command]
pub fn calendar_range(app: AppHandle, from: chrono::NaiveDate, to: chrono::NaiveDate) -> Result<Value, String> {
    let (geplant, erledigt) = kalender::zeitraum(&*state_conn(&app)?, from, to).map_err(e2s)?;
    Ok(json!({"planned": geplant, "done": erledigt}))
}

#[tauri::command]
pub fn calendar_save(app: AppHandle, entry: kalender::Eintrag) -> Result<i64, String> {
    let entry = kalender::Eintrag { herkunft: "hand".into(), ..entry };
    kalender::speichern(&*state_conn(&app)?, &entry).map_err(e2s)
}

#[tauri::command]
pub fn calendar_delete(app: AppHandle, id: i64) -> Result<(), String> {
    kalender::loeschen(&*state_conn(&app)?, id).map_err(e2s)
}

#[tauri::command]
pub fn calendar_move(app: AppHandle, id: i64, to: chrono::NaiveDate) -> Result<(), String> {
    kalender::verschieben(&*state_conn(&app)?, id, to).map_err(e2s)
}

#[tauri::command]
pub fn calendar_skip(app: AppHandle, id: i64, skip: bool) -> Result<(), String> {
    kalender::ausfallen(&*state_conn(&app)?, id, skip).map_err(e2s)
}

/// Welche Aktivitaet gehoert zur Einheit: "auto", "keine" oder ihre Nummer.
#[tauri::command]
pub fn calendar_match(app: AppHandle, id: i64, activity: String) -> Result<(), String> {
    let auto = activity == "auto";
    kalender::zuordnen(&*state_conn(&app)?, id, activity.parse().ok(), auto).map_err(e2s)
}

// --- Version und Updates -----------------------------------------------------------

/// Oeffentlicher Schluessel, mit dem Updates geprueft werden. Er kommt beim Bauen
/// aus der CI; ohne ihn sucht die App keine Updates.
const PUBKEY: Option<&str> = option_env!("SPORTPULT_UPDATE_PUBKEY");
const UPDATE_URL: &str = "https://github.com/martin2o10/sportpult/releases/latest/download/latest.json";

#[tauri::command]
pub fn app_info(app: AppHandle) -> Value {
    json!({"version": app.package_info().version.to_string(), "updates": pubkey().is_some()})
}

fn pubkey() -> Option<&'static str> {
    PUBKEY.map(str::trim).filter(|k| !k.is_empty())
}

async fn update_suchen(app: &AppHandle) -> Result<Option<tauri_plugin_updater::Update>, String> {
    use tauri_plugin_updater::UpdaterExt;
    let key = pubkey().ok_or("Updates sind in dieser Version noch nicht eingerichtet")?;
    app.updater_builder()
        .pubkey(key)
        .endpoints(vec![UPDATE_URL.parse().map_err(e2s)?])
        .map_err(e2s)?
        .build()
        .map_err(e2s)?
        .check()
        .await
        .map_err(|_| "Die Suche nach Updates hat nicht geklappt. Bitte später noch einmal versuchen".to_string())
}

/// Fragt GitHub nach einer neueren Version, nur auf Knopfdruck.
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<Value>, String> {
    Ok(update_suchen(&app).await?.map(|u| json!({"version": u.version, "notes": u.body})))
}

/// Laedt das Update, prueft die Signatur, installiert und startet neu.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    let update = update_suchen(&app).await?.ok_or("Sportpult ist schon aktuell")?;
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|_| "Das Update ließ sich nicht installieren. Deine Daten sind unverändert".to_string())?;
    crate::benachrichtigung::neustart_vorbereiten(&app);
    app.restart();
}
