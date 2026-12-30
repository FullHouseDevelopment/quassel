mod commands;
mod inject;
mod output_server;
mod tray;
mod updates;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn attach_desktop_plugins<R: tauri::Runtime>(
    builder: tauri::Builder<R>,
) -> tauri::Builder<R> {
    // Updater kommt aus tauri.conf (+ pubkey-Merge in build.rs), nicht doppelt hier registrieren.
    builder
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn single_instance_plugin<R: tauri::Runtime>(
) -> tauri::plugin::TauriPlugin<R> {
    tauri_plugin_single_instance::init(|app, _argv, _cwd| {
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.unminimize();
            let _ = win.show();
            let _ = win.set_focus();
        }
    })
}

use output_server::{create_state, run_server};
use tauri::Manager;

/// Gleiches Icon wie in der EXE-Ressource (`icon.ico` via tauri-build) — Titelleiste/Taskleiste.
#[cfg(windows)]
fn apply_quassel_window_icon(app: &tauri::App) {
  use tauri::image::Image;
  let Ok(icon) = Image::from_app_icon_resource(32) else {
    return;
  };
  if let Some(win) = app.get_webview_window("main") {
    let _ = win.set_icon(icon);
  }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
  let last_result = create_state();
  let last_result_clone = last_result.clone();

  #[cfg(not(any(target_os = "android", target_os = "ios")))]
  let builder = tauri::Builder::default().plugin(single_instance_plugin());

  #[cfg(any(target_os = "android", target_os = "ios"))]
  let builder = tauri::Builder::default();

  let builder = builder
    .plugin(tauri_plugin_local_transcribe::init())
    .plugin(tauri_plugin_dialog::init())
    .plugin(tauri_plugin_mic_recorder::init())
    .plugin(tauri_plugin_shell::init())
    .plugin(tauri_plugin_http::init())
    .plugin(tauri_plugin_store::Builder::new().build())
    .plugin(tauri_plugin_clipboard_manager::init());

  #[cfg(not(any(target_os = "android", target_os = "ios")))]
  let builder = attach_desktop_plugins(builder);

  #[cfg(not(any(target_os = "android", target_os = "ios")))]
  let builder = builder.on_window_event(|window, event| tray::on_main_window_event(window, event));

  builder
    .manage(last_result)
    .invoke_handler(tauri::generate_handler![
      commands::inject_text,
      commands::capture_inject_target,
      commands::convert_audio_to_wav,
      commands::transcribe_audio,
      commands::remove_recording_file_if_safe,
      commands::check_ffmpeg,
      commands::quit_app,
      commands::write_text_file,
      updates::check_all_updates,
      updates::open_external_url,
    ])
    .setup(move |app| {
      app.handle().plugin(
        tauri_plugin_log::Builder::default()
          .level(log::LevelFilter::Info)
          .build(),
      )?;

      // Output-API Server im Hintergrund starten (Port 9876)
      tauri::async_runtime::spawn(async move {
        run_server(9876, last_result_clone).await;
      });

      #[cfg(not(any(target_os = "android", target_os = "ios")))]
      {
        let app_handle = app.handle().clone();
        tauri::async_runtime::spawn(async move {
          commands::cleanup_orphan_recording_artifacts(app_handle).await;
        });
      }

      #[cfg(windows)]
      apply_quassel_window_icon(app);

      #[cfg(not(any(target_os = "android", target_os = "ios")))]
      {
        tray::setup_tray(app)?;
        tray::register_force_quit_shortcut(app.handle())?;
      }

      Ok(())
    })
    .run(tauri::generate_context!())
    .expect("error while running tauri application");
}
