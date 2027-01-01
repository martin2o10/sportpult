//! Commands rund um den eigenen Einfluss auf den Plan: Uebungen, Vorschlag,
//! Rueckgaengig, Schwachstellen, Pause und "Ich habe jetzt Zeit".

use chrono::NaiveDate;
use serde_json::{json, Value};
use sportpult_plan::schwachstellen::{self, Schwachstelle};
use sportpult_plan::struktur::{Einheit, Uebung};
use sportpult_plan::{ablauf, jetzt, kalender, mitreden, pause, profil, rueckgaengig, uebungen};
use tauri::AppHandle;

use crate::{heute, state_conn};

type R<T> = Result<T, String>;

fn e2s(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Haelt den Stand vor einer Aenderung fest, siehe rueckgaengig.rs.
#[tauri::command]
pub fn undo_mark(app: AppHandle) -> R<()> {
    rueckgaengig::merken(&*state_conn(&app)?).map_err(e2s)
}

#[tauri::command]
pub fn undo(app: AppHandle) -> R<bool> {
    rueckgaengig::zurueck(&*state_conn(&app)?).map_err(e2s)
}

// --- Uebungen ----------------------------------------------------------------------

/// Anleitung zur Uebung und drei andere fuer dieselben Muskeln.
#[tauri::command]
pub fn exercise_options(app: AppHandle, name: String, unit: Vec<String>) -> R<Value> {
    let conn = state_conn(&app)?;
    let g = uebungen::geraete(&profil::laden(&conn).map_err(e2s)?.ausruestung);
    let gesperrt = mitreden::gesperrte(&conn).map_err(e2s)?;
    Ok(json!({"uebung": uebungen::finden(&name), "andere": uebungen::alternativen(&name, &g, &gesperrt, &unit)}))
}

/// `exercise` leer streicht. `proposal`: `unit` ist die Stelle im Vorschlag.
#[tauri::command]
pub fn exercise_change(app: AppHandle, unit: i64, nr: usize, exercise: Option<Uebung>, always: bool, proposal: bool) -> R<()> {
    let conn = state_conn(&app)?;
    if proposal {
        return mitreden::im_vorschlag(&conn, unit as usize, nr, exercise.as_ref(), always).map_err(e2s);
    }
    mitreden::aendern(&conn, unit, nr, exercise.as_ref(), always, heute()).map(|_| ()).map_err(e2s)
}

#[tauri::command]
pub fn exercise_dislike(app: AppHandle, name: String) -> R<Vec<String>> {
    mitreden::nicht_moegen(&*state_conn(&app)?, &name, heute()).map_err(e2s)
}

#[tauri::command]
pub fn exercise_allow(app: AppHandle, name: String) -> R<()> {
    mitreden::sperren(&*state_conn(&app)?, &name, false).map_err(e2s)
}

#[tauri::command]
pub fn exercise_wishes(app: AppHandle) -> R<Vec<mitreden::Wunsch>> {
    mitreden::wuensche(&*state_conn(&app)?).map_err(e2s)
}

/// Feste Werte zu einer Uebung wieder aufheben.
#[tauri::command]
pub fn exercise_wish_remove(app: AppHandle, name: String) -> R<()> {
    mitreden::aufheben(&*state_conn(&app)?, &name).map_err(e2s)
}

#[tauri::command]
pub fn exercises_list(app: AppHandle) -> R<Value> {
    uebungen::liste(&*state_conn(&app)?).map_err(e2s)
}

#[tauri::command]
pub fn exercise_week(app: AppHandle) -> R<Value> {
    uebungen::der_woche(&*state_conn(&app)?, heute()).map_err(e2s)
}

/// Muskelgruppe und Geraet fuer die Uebungsvorschlaege.
#[tauri::command]
pub fn exercise_focus(app: AppHandle, focus: uebungen::Fokus) -> R<()> {
    uebungen::fokus_setzen(&*state_conn(&app)?, &focus).map_err(e2s)
}

#[tauri::command]
pub fn exercise_plan(app: AppHandle, key: String) -> R<Value> {
    uebungen::einplanen(&*state_conn(&app)?, &key, heute()).map_err(e2s)
}

/// Sucht auf YouTube nach einem Video. Die Adresse entsteht nur aus dem Katalog.
#[tauri::command]
pub fn exercise_video(app: AppHandle, key: String) -> R<()> {
    use tauri_plugin_opener::OpenerExt;
    let e = uebungen::alle().iter().find(|e| e.key == key).ok_or("Diese Übung gibt es nicht")?;
    let begriff: String = e.englisch.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '+' }).collect();
    let url = format!("https://www.youtube.com/results?search_query={begriff}+exercise+technique");
    app.opener().open_url(&url, None::<&str>).map_err(|_| format!("Der Browser ließ sich nicht öffnen. Öffne diese Adresse bitte selbst: {url}"))
}

// --- Vorschlag -----------------------------------------------------------------------

#[tauri::command]
pub fn proposal_change(app: AppHandle, units: Vec<Einheit>) -> R<()> {
    ablauf::vorschlag_aendern(&*state_conn(&app)?, units).map_err(e2s)
}

#[tauri::command]
pub fn proposal_accept(app: AppHandle) -> R<ablauf::Ergebnis> {
    ablauf::vorschlag_annehmen(&*state_conn(&app)?, heute()).map_err(e2s)
}

#[tauri::command]
pub fn proposal_discard(app: AppHandle) -> R<()> {
    ablauf::vorschlag_verwerfen(&*state_conn(&app)?).map_err(e2s)
}

// --- Pause -----------------------------------------------------------------------------

#[tauri::command]
pub fn pause_done(app: AppHandle, gentle: bool) -> R<usize> {
    pause::erledigen(&*state_conn(&app)?, gentle, heute()).map_err(e2s)
}

#[tauri::command]
pub fn holiday_set(app: AppHandle, from: NaiveDate, to: NaiveDate) -> R<String> {
    pause::urlaub(&*state_conn(&app)?, from, to, heute()).map_err(e2s)
}

// --- Jetzt Zeit -------------------------------------------------------------------------

#[tauri::command]
pub fn now_options(app: AppHandle, minutes: u32, mood: jetzt::Laune) -> R<Vec<jetzt::Vorschlag>> {
    let conn = state_conn(&app)?;
    // Ohne Gesundheitswerte zaehlt nur, was der Nutzer sagt.
    let form = sportpult_analysis::gesundheit::heute(&conn, chrono::Utc::now()).ok().flatten();
    jetzt::vorschlaege(&conn, minutes, mood, form.map(|f| f.stufe), heute()).map_err(e2s)
}

#[tauri::command]
pub fn now_take(app: AppHandle, unit: Einheit, plan: Option<i64>) -> R<Option<kalender::Eintrag>> {
    let conn = state_conn(&app)?;
    let id = jetzt::machen(&conn, &unit, plan).map_err(e2s)?;
    let (g, _) = kalender::zeitraum(&conn, heute() - chrono::Duration::days(7), heute() + chrono::Duration::days(7)).map_err(e2s)?;
    Ok(g.into_iter().find(|e| e.id == Some(id)))
}

// --- Schwachstellen -----------------------------------------------------------------------

#[tauri::command]
pub fn weak_list(app: AppHandle) -> R<Value> {
    schwachstellen::seite(&*state_conn(&app)?).map_err(e2s)
}

#[tauri::command]
pub fn weak_save(app: AppHandle, spot: Schwachstelle) -> R<i64> {
    schwachstellen::speichern(&*state_conn(&app)?, &spot).map_err(e2s)
}

#[tauri::command]
pub fn weak_delete(app: AppHandle, id: i64) -> R<()> {
    schwachstellen::loeschen(&*state_conn(&app)?, id).map_err(e2s)
}

#[tauri::command]
pub fn weak_end(app: AppHandle, id: i64, ended: bool) -> R<()> {
    schwachstellen::beenden(&*state_conn(&app)?, id, ended).map_err(e2s)
}

#[tauri::command]
pub fn weak_question(app: AppHandle) -> R<Option<Value>> {
    schwachstellen::frage(&*state_conn(&app)?, heute()).map_err(e2s)
}

#[tauri::command]
pub fn weak_answer(app: AppHandle, id: i64, activity: i64, date: NaiveDate, level: i64) -> R<()> {
    schwachstellen::antworten(&*state_conn(&app)?, id, activity, date, level).map_err(e2s)
}

#[tauri::command]
pub fn weak_plan_set(app: AppHandle, on: bool) -> R<()> {
    schwachstellen::im_plan_setzen(&*state_conn(&app)?, on).map_err(e2s)
}
