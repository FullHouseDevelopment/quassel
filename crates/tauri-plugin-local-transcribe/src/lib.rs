use local_transcribe_core::progress::ProgressSink;
use local_transcribe_core::LocalTranscribeService;
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager, Runtime, State};

const PROGRESS_EVENT: &str = "local-transcribe://progress";

pub struct LocalTranscribeState {
    pub service: Mutex<LocalTranscribeService>,
}

struct TauriProgress {
    window: tauri::WebviewWindow,
}

impl ProgressSink for TauriProgress {
    fn on_progress(&self, event: local_transcribe_core::progress::ProgressEvent) {
        let _ = self.window.emit(PROGRESS_EVENT, &event);
    }
}

#[derive(Default)]
pub struct LocalTranscribePlugin;

impl LocalTranscribePlugin {
    pub fn init<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
        tauri::plugin::Builder::new("local-transcribe")
            .setup(|app, _| {
                let dir = app
                    .path()
                    .app_local_data_dir()
                    .map_err(|e| e.to_string())?
                    .join("local-transcribe");
                let service = LocalTranscribeService::new(dir)?;
                app.manage(LocalTranscribeState {
                    service: Mutex::new(service),
                });
                Ok(())
            })
            .invoke_handler(tauri::generate_handler![
                catalog,
                hardware_profile,
                recommend,
                status,
                install,
                update_runtime,
                transcribe,
                check_runtime_updates,
                manage,
            ])
            .build()
    }
}

fn service<'a, R: Runtime>(
    state: State<'a, LocalTranscribeState>,
) -> Result<std::sync::MutexGuard<'a, LocalTranscribeService>, String> {
    state
        .service
        .lock()
        .map_err(|_| "LocalTranscribe lock poisoned".into())
}

#[tauri::command]
fn catalog(state: State<'_, LocalTranscribeState>) -> Result<serde_json::Value, String> {
    let svc = service(state)?;
    Ok(serde_json::to_value(svc.catalog()).map_err(|e| e.to_string())?)
}

#[tauri::command]
fn hardware_profile(state: State<'_, LocalTranscribeState>) -> Result<serde_json::Value, String> {
    let svc = service(state)?;
    Ok(serde_json::to_value(svc.hardware_profile()).map_err(|e| e.to_string())?)
}

#[tauri::command]
fn recommend(state: State<'_, LocalTranscribeState>) -> Result<serde_json::Value, String> {
    let svc = service(state)?;
    Ok(serde_json::to_value(svc.recommend()).map_err(|e| e.to_string())?)
}

#[derive(Deserialize)]
struct StatusArgs {
    engine_id: String,
    configured_path: Option<String>,
}

#[tauri::command]
async fn status(
    state: State<'_, LocalTranscribeState>,
    args: StatusArgs,
) -> Result<serde_json::Value, String> {
    let svc = service(state)?;
    svc.status(&args.engine_id, args.configured_path.as_deref())
        .await
}

#[derive(Deserialize)]
struct InstallArgs {
    engine_id: String,
    model_id: String,
}

#[tauri::command]
async fn install(
    window: tauri::WebviewWindow,
    state: State<'_, LocalTranscribeState>,
    args: InstallArgs,
) -> Result<serde_json::Value, String> {
    let sink: Arc<dyn ProgressSink> = Arc::new(TauriProgress {
        window: window.clone(),
    });
    let svc = service(state)?;
    svc.install(&args.engine_id, &args.model_id, sink).await
}

#[derive(Deserialize)]
struct EngineArgs {
    engine_id: String,
}

#[tauri::command]
async fn update_runtime(
    window: tauri::WebviewWindow,
    state: State<'_, LocalTranscribeState>,
    args: EngineArgs,
) -> Result<serde_json::Value, String> {
    let sink: Arc<dyn ProgressSink> = Arc::new(TauriProgress { window });
    let svc = service(state)?;
    svc.update_runtime(&args.engine_id, sink).await
}

#[derive(Deserialize)]
struct TranscribeArgs {
    engine_id: String,
    wav_path: String,
    model_id: String,
    language: Option<String>,
    configured_path: Option<String>,
}

#[tauri::command]
async fn transcribe(
    state: State<'_, LocalTranscribeState>,
    args: TranscribeArgs,
) -> Result<String, String> {
    let svc = service(state)?;
    svc.transcribe(
        &args.engine_id,
        &args.wav_path,
        &args.model_id,
        args.language.as_deref(),
        args.configured_path.as_deref(),
    )
    .await
}

#[tauri::command]
async fn check_runtime_updates(
    state: State<'_, LocalTranscribeState>,
    args: EngineArgs,
) -> Result<serde_json::Value, String> {
    let svc = service(state)?;
    svc.check_runtime_updates(&args.engine_id).await
}

#[derive(Deserialize)]
struct ManageArgs {
    engine_id: String,
    action: String,
    model_filename: Option<String>,
    configured_path: Option<String>,
}

#[tauri::command]
async fn manage(
    window: tauri::WebviewWindow,
    state: State<'_, LocalTranscribeState>,
    args: ManageArgs,
) -> Result<serde_json::Value, String> {
    let sink: Arc<dyn ProgressSink> = Arc::new(TauriProgress { window });
    let svc = service(state)?;
    svc
        .manage(
            &args.engine_id,
            &args.action,
            args.model_filename.as_deref(),
            args.configured_path.as_deref(),
            sink,
        )
        .await
}

pub fn init<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    LocalTranscribePlugin::init()
}