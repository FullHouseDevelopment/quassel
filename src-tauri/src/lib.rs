mod commands;
mod output_server;

use output_server::{create_state, run_server};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
  let last_result = create_state();
  let last_result_clone = last_result.clone();

  tauri::Builder::default()
    .plugin(tauri_plugin_dialog::init())
    .plugin(tauri_plugin_mic_recorder::init())
    .plugin(tauri_plugin_shell::init())
    .plugin(tauri_plugin_http::init())
    .plugin(tauri_plugin_store::Builder::new().build())
    .plugin(tauri_plugin_clipboard_manager::init())
    .plugin(tauri_plugin_global_shortcut::Builder::new().build())
    .manage(last_result)
    .invoke_handler(tauri::generate_handler![
      commands::inject_text,
      commands::convert_audio_to_wav,
      commands::transcribe_audio,
      commands::transcribe_audio_local,
      commands::detect_whisper,
      commands::download_and_install_whisper,
      commands::download_whisper_model,
    ])
    .setup(move |app| {
      if cfg!(debug_assertions) {
        app.handle().plugin(
          tauri_plugin_log::Builder::default()
            .level(log::LevelFilter::Info)
            .build(),
        )?;
      }

      // Output-API Server im Hintergrund starten (Port 9876)
      tauri::async_runtime::spawn(async move {
        run_server(9876, last_result_clone).await;
      });

      Ok(())
    })
    .run(tauri::generate_context!())
    .expect("error while running tauri application");
}
