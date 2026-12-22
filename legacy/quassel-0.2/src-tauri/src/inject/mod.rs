//! Plattformübergreifendes Einfügen: Ziel beim Aufnahmestart merken, beim Paste wiederherstellen.
use enigo::{Direction, Keyboard, Key, Settings};
use std::sync::Mutex;

#[cfg(windows)]
mod windows;
#[cfg(target_os = "macos")]
mod macos;

static INJECT_TARGET: Mutex<Option<PlatformTarget>> = Mutex::new(None);

enum PlatformTarget {
    #[cfg(windows)]
    Hwnd(isize),
    #[cfg(target_os = "macos")]
    Pid(i32),
}

impl Clone for PlatformTarget {
    fn clone(&self) -> Self {
        match self {
            #[cfg(windows)]
            PlatformTarget::Hwnd(h) => PlatformTarget::Hwnd(*h),
            #[cfg(target_os = "macos")]
            PlatformTarget::Pid(p) => PlatformTarget::Pid(*p),
        }
    }
}

fn store_target(target: PlatformTarget) {
    if let Ok(mut guard) = INJECT_TARGET.lock() {
        *guard = Some(target);
    }
}

fn restore_target() {
    let target = INJECT_TARGET.lock().ok().and_then(|g| g.clone());
    let Some(target) = target else { return };
    match target {
        #[cfg(windows)]
        PlatformTarget::Hwnd(hwnd) => windows::focus_hwnd(hwnd),
        #[cfg(target_os = "macos")]
        PlatformTarget::Pid(pid) => macos::focus_pid(pid),
    }
}

/// Vordergrund-Ziel speichern (nicht die eigene App).
pub fn capture(_app: &tauri::AppHandle) -> Result<(), String> {
    #[cfg(windows)]
    {
        if let Some(fg) = windows::foreground_hwnd() {
            if !windows::is_own_hwnd(fg) {
                store_target(PlatformTarget::Hwnd(fg));
            }
        }
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(fg) = macos::frontmost_pid() {
            if fg != macos::own_pid() {
                store_target(PlatformTarget::Pid(fg));
            }
        }
        return Ok(());
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Ok(())
    }
}

/// Gespeichertes Ziel fokussieren und Einfügen-Tastenkombination senden (Clipboard muss gesetzt sein).
pub fn paste() -> Result<(), String> {
    restore_target();
    std::thread::sleep(std::time::Duration::from_millis(80));

    let mut enigo = enigo::Enigo::new(&Settings::default()).map_err(|e| e.to_string())?;

    #[cfg(target_os = "macos")]
    {
        let _ = enigo.key(Key::Meta, Direction::Press);
        let _ = enigo.key(Key::Unicode('v'), Direction::Click);
        let _ = enigo.key(Key::Meta, Direction::Release);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = enigo.key(Key::Control, Direction::Press);
        let _ = enigo.key(Key::Unicode('v'), Direction::Click);
        let _ = enigo.key(Key::Control, Direction::Release);
    }

    Ok(())
}
