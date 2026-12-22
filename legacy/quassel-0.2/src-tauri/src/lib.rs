mod commands;
mod inject;
mod output_server;
mod updates;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn attach_desktop_plugins<R: tauri::Runtime>(
    builder: tauri::Builder<R>,
) -> tauri::Builder<R> {
    let builder = builder
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build());
    #[cfg(has_updater_pubkey)]
    {
        builder.plugin(
            tauri_plugin_updater::Builder::new()
                .pubkey(include_str!("../updater.pub"))
                .build(),
        )
    }
    #[cfg(not(has_updater_pubkey))]
    {
        builder
    }
}

use output_server::{create_state, run_server};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
  let last_result = create_state();
  let last_result_clone = last_result.clone();

  let builder = tauri::Builder::default()
    .plugin(tauri_plugin_dialog::init())
    .plugin(tauri_plugin_mic_recorder::init())
    .plugin(tauri_plugin_shell::init())
    .plugin(tauri_plugin_http::init())
    .plugin(tauri_plugin_store::Builder::new().build())
    .plugin(tauri_plugin_clipboard_manager::init());

  #[cfg(not(any(target_os = "android", target_os = "ios")))]
  let builder = attach_desktop_plugins(builder);

  builder
    .manage(last_result)
    .invoke_handler(tauri::generate_handler![
      commands::inject_text,
      commands::capture_inject_target,
      commands::convert_audio_to_wav,
      commands::transcribe_audio,
      commands::transcribe_audio_local,
      commands::remove_recording_file_if_safe,
      commands::manage_whisper,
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

      Ok(())
    })
    .run(tauri::generate_context!())
    .expect("error while running tauri application");
}
