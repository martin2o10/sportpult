//! Hinweise von Windows und das Symbol neben der Uhr. Was wann zu sagen ist,
//! entscheidet hinweise.rs im Plan-Crate.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{json, Value};
use sportpult_plan::hinweise::{self, Einstellung};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WindowEvent};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_notification::NotificationExt;

use crate::{app_meta_get, app_meta_set, basis_ordner, eigene_verbindung, state_conn};

/// Mit diesem Zusatz startet Windows die App beim Anmelden, ohne Fenster.
pub const IM_HINTERGRUND: &str = "--hintergrund";
/// Nach einem gewollten Neustart soll das Fenster auch dann erscheinen.
const ZEIGEN: &str = "fenster-zeigen";

/// Ohne Symbol neben der Uhr kaeme man nicht mehr an ein verstecktes Fenster.
static SYMBOL_DA: AtomicBool = AtomicBool::new(false);

pub fn fenster_zeigen(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Vor app.restart() aufrufen.
pub fn neustart_vorbereiten(app: &AppHandle) {
    if let Ok(d) = basis_ordner(app) {
        let _ = std::fs::write(d.join(ZEIGEN), "");
    }
    #[cfg(windows)]
    tauri_plugin_single_instance::destroy(app);
}

fn symbol_anlegen(app: &AppHandle) -> tauri::Result<()> {
    let auf = MenuItem::with_id(app, "auf", "Sportpult öffnen", true, None::<&str>)?;
    let zu = MenuItem::with_id(app, "zu", "Sportpult beenden", true, None::<&str>)?;
    let mut t = TrayIconBuilder::with_id("sportpult")
        .tooltip("Sportpult")
        .menu(&Menu::with_items(app, &[&auf, &zu])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "auf" => fenster_zeigen(app),
            "zu" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|t, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                fenster_zeigen(t.app_handle());
            }
        });
    if let Some(i) = app.default_window_icon() {
        t = t.icon(i.clone());
    }
    t.build(app)?;
    SYMBOL_DA.store(true, Ordering::Relaxed);
    Ok(())
}

/// Symbol, Fenster und der Blick auf die Uhr. Am Ende des Setups.
pub fn einrichten(app: &AppHandle) {
    // Unter Linux, nur zum Entwickeln, fehlt die noetige Bibliothek oft.
    if cfg!(any(windows, target_os = "macos")) {
        if let Err(e) = symbol_anlegen(app) {
            eprintln!("Kein Symbol neben der Uhr: {e}");
        }
    }
    let gewollt = basis_ordner(app).is_ok_and(|d| std::fs::remove_file(d.join(ZEIGEN)).is_ok());
    let still = std::env::args().any(|a| a == IM_HINTERGRUND) && !gewollt && SYMBOL_DA.load(Ordering::Relaxed);
    if !still {
        fenster_zeigen(app);
    }
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(60));
        let faellig = eigene_verbindung(&app).and_then(|c| hinweise::faellig(&c, chrono::Local::now().naive_local()).map_err(|e| e.to_string()));
        if let Ok(Some(h)) = faellig {
            let _ = zeigen(&app, &h.titel, &h.text);
        }
    });
}

fn zeigen(app: &AppHandle, titel: &str, text: &str) -> Result<(), String> {
    app.notification().builder().title(titel).body(text).show().map_err(|_| "Windows hat den Hinweis nicht angenommen. Schau in den Windows-Einstellungen unter „Benachrichtigungen“ nach.".into())
}

/// Schliessen versteckt nur, solange Hinweise gewuenscht sind.
pub fn fenster_ereignis(fenster: &tauri::Window, e: &WindowEvent) {
    let WindowEvent::CloseRequested { api, .. } = e else { return };
    if fenster.label() != "main" {
        return;
    }
    let app = fenster.app_handle();
    let Ok(conn) = state_conn(app) else { return };
    let bleibt = SYMBOL_DA.load(Ordering::Relaxed) && hinweise::einstellung(&conn).is_ok_and(|e| e.hintergrund && e.etwas_an());
    if !bleibt {
        // Sonst liefe die App ohne Fenster weiter, falls die Garmin-Anmeldung offen ist.
        app.exit(0);
        return;
    }
    api.prevent_close();
    let _ = fenster.hide();
    if app_meta_get(&conn, "hintergrund_erklaert").is_none() {
        app_meta_set(&conn, "hintergrund_erklaert", "ja");
        let _ = zeigen(app, "Sportpult läuft weiter", "So kann dich die App erinnern. Du findest sie unten rechts neben der Uhr, mit der rechten Maustaste kannst du sie beenden.");
    }
}

#[tauri::command]
pub fn notify_get(app: AppHandle) -> Result<Value, String> {
    let e = hinweise::einstellung(&*state_conn(&app)?).map_err(|e| e.to_string())?;
    Ok(json!({"einstellung": e, "autostart": app.autolaunch().is_enabled().unwrap_or(false)}))
}

#[tauri::command]
pub fn notify_set(app: AppHandle, settings: Einstellung) -> Result<(), String> {
    hinweise::einstellen(&*state_conn(&app)?, &settings).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn notify_autostart(app: AppHandle, on: bool) -> Result<(), String> {
    let a = app.autolaunch();
    if on { a.enable() } else { a.disable() }.map_err(|_| "Windows hat die Änderung nicht angenommen.".to_string())
}

#[tauri::command]
pub fn notify_test(app: AppHandle) -> Result<(), String> {
    zeigen(&app, "So sieht ein Hinweis aus", "Morgen steht an: Krafttraining, 50 Minuten")
}
