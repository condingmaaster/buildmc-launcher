//! Was der Launcher erledigt, ohne dass jemand hinschaut.
//!
//! - Versions-Wecker und Launcher-Updates werden hier geprueft, nicht in der
//!   Oberflaeche: das laeuft auch, wenn das Fenster im Infobereich liegt.
//!   Ein Treffer geht als Ereignis an die Oberflaeche (Hinweis im Fenster)
//!   und -- wenn das Fenster gerade nicht im Blick ist -- als
//!   Systembenachrichtigung.
//! - Hintergrundmodus: Fenster schliessen legt den Launcher in den
//!   Infobereich, statt ihn zu beenden. Nur wenn der Nutzer das einschaltet.

use std::collections::HashSet;
use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

const FIRST: std::time::Duration = std::time::Duration::from_secs(15);
const AGAIN: std::time::Duration = std::time::Duration::from_secs(3 * 60 * 60);
const TRAY_ID: &str = "buildmc";
/// Kommandozeilenschalter fuer den Systemstart: nur in den Infobereich.
pub const HIDDEN_ARG: &str = "--hidden";

fn window_in_view(app: &AppHandle) -> bool {
    app.get_webview_window("main")
        .map(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
        .unwrap_or(false)
}

/// Systembenachrichtigung, wenn eingeschaltet und das Fenster nicht im Blick ist.
fn desktop(app: &AppHandle, title: &str, body: &str) {
    if !crate::store::load_config().desktop_notifications || window_in_view(app) {
        return;
    }
    let _ = app.notification().builder().title(title).body(body).show();
}

/// Welche Launcher-Fassungen schon gemeldet wurden -- auch ueber Neustarts
/// hinweg, sonst kaeme bei jedem Systemstart dieselbe Meldung.
fn update_already_told(version: &str) -> bool {
    let path = crate::paths::root().map(|r| r.join("notified-updates.json"));
    let Ok(path) = path else { return false };
    let mut seen: HashSet<String> = std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    if !seen.insert(version.to_string()) {
        return true;
    }
    let _ = crate::store::write(&path, &seen);
    false
}

async fn round(app: &AppHandle) {
    if let Ok(ready) = crate::discover::check_watches().await {
        for w in &ready {
            let _ = app.emit("watch-ready", w);
            desktop(
                app,
                &format!("{} gibt es jetzt für {}", w.title, w.mc_version),
                &format!("Fassung {} · im Launcher unter Entdecken → Versions-Wecker", w.ready_version.as_deref().unwrap_or("")),
            );
        }
    }
    if let Ok(Some(u)) = crate::commands::check_for_update().await {
        if !update_already_told(&u.version) {
            desktop(app, &format!("BuildMC Launcher {} ist da", u.version),
                    &u.summary.first().cloned().unwrap_or_else(|| "Fehlerbehebungen und Verbesserungen".into()));
        }
    }
}

/// Startet die regelmaessige Pruefung. Nur einmal aufrufen.
pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST).await;
        loop {
            round(&app).await;
            tokio::time::sleep(AGAIN).await;
        }
    });
}

pub fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

static TRAY_LOCK: Mutex<()> = Mutex::new(());

/// Zeigt oder versteckt das Symbol im Infobereich passend zur Einstellung.
pub fn sync_tray(app: &AppHandle) {
    let _guard = TRAY_LOCK.lock();
    let want = crate::store::load_config().background_mode;
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_visible(want);
        return;
    }
    if !want {
        return;
    }
    let build = || -> tauri::Result<()> {
        let open = MenuItem::with_id(app, "open", "Launcher öffnen", true, None::<&str>)?;
        let quit = MenuItem::with_id(app, "quit", "Beenden", true, None::<&str>)?;
        let menu = Menu::with_items(app, &[&open, &quit])?;
        let mut b = TrayIconBuilder::with_id(TRAY_ID)
            .tooltip("BuildMC Launcher")
            .menu(&menu)
            .show_menu_on_left_click(false)
            .on_menu_event(|app, e| match e.id.as_ref() {
                "open" => show_window(app),
                "quit" => app.exit(0),
                _ => {}
            })
            .on_tray_icon_event(|tray, e| {
                if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                    show_window(tray.app_handle());
                }
            });
        if let Some(icon) = app.default_window_icon() {
            b = b.icon(icon.clone());
        }
        b.build(app)?;
        Ok(())
    };
    if let Err(e) = build() {
        eprintln!("[hintergrund] Infobereich-Symbol ließ sich nicht anlegen: {e}");
    }
}

/// Mit dem System starten an- oder abschalten. Die Store-Fassung kann das
/// nicht ueber diesen Weg (ihr Registerzugriff ist abgeschirmt).
pub fn sync_autostart(app: &AppHandle) -> crate::Result<()> {
    use tauri_plugin_autostart::ManagerExt;
    if crate::update::is_store_build() {
        return Ok(());
    }
    let c = crate::store::load_config();
    let want = c.background_mode && c.start_with_system;
    let al = app.autolaunch();
    let is = al.is_enabled().unwrap_or(false);
    let r = if want && !is { al.enable() } else if !want && is { al.disable() } else { Ok(()) };
    r.map_err(|e| crate::Error::other(format!("Autostart ließ sich nicht ändern: {e}")))
}
