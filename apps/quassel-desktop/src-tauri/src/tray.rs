//! Infobereich-Icon (System Tray) und „in Tray minimieren“ statt Beenden.
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    App, AppHandle, Emitter, Manager, Runtime, Window, WindowEvent,
};

pub const EVENT_REQUEST_QUIT: &str = "quassel://request-quit";

pub const TRAY_ID: &str = "main-tray";
const MENU_SHOW: &str = "tray-show";
const MENU_QUIT: &str = "tray-quit";

/// Sofort beenden – auch wenn die Webview (z. B. WASM-Modell) hängt.
pub fn force_quit() {
    log::info!("Quassel wird beendet");
    std::process::exit(0);
}

pub fn request_quit_from_ui<R: Runtime>(app: &AppHandle<R>) {
    show_main_window(app);
    let _ = app.emit(EVENT_REQUEST_QUIT, ());
}

#[cfg(windows)]
fn close_button_means_quit() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};
    // SHIFT gedrückt beim Schließen → wirklich beenden (ohne Tray).
    unsafe { (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16) & 0x8000 != 0 }
}

#[cfg(not(windows))]
fn close_button_means_quit() -> bool {
    false
}

pub fn setup_tray<R: Runtime>(app: &App<R>) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, MENU_SHOW, "Quassel anzeigen", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, "Quassel beenden", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;

    let Some(icon) = app.default_window_icon().cloned() else {
        log::error!("Kein Fenster-Icon – Infobereich-Icon wird nicht erstellt");
        return Ok(());
    };

    let _tray = TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("Quassel")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|_app, event| match event.id.as_ref() {
            MENU_SHOW => show_main_window(_app),
            MENU_QUIT => {
                request_quit_from_ui(_app);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}

/// Notfall-Beenden per Tastatur, wenn die Oberfläche blockiert ist.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn register_force_quit_shortcut<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

    let shortcut = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyQ);
    match app.global_shortcut().on_shortcut(shortcut, |_, _, event| {
        if event.state == ShortcutState::Pressed {
            std::thread::spawn(force_quit);
        }
    }) {
        Ok(()) => log::info!("Notfall-Shortcut Strg+Shift+Q registriert"),
        Err(e) => log::warn!("Notfall-Shortcut Strg+Shift+Q nicht registriert: {e}"),
    }
    Ok(())
}

pub fn on_main_window_event(window: &Window, event: &WindowEvent) {
    if window.label() != "main" {
        return;
    }
    if let WindowEvent::CloseRequested { api, .. } = event {
        if close_button_means_quit() {
            request_quit_from_ui(window.app_handle());
            api.prevent_close();
            return;
        }
        let _ = window.hide();
        api.prevent_close();
    }
}

fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}