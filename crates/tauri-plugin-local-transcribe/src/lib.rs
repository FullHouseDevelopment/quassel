use local_transcribe_core::progress::ProgressSink;
use local_transcribe_core::LocalTranscribeService;
use std::sync::Arc;
use tokio::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

const PROGRESS_EVENT: &str = "local-transcribe://progress";

pub struct LocalTranscribeState {
    pub service: Mutex<LocalTranscribeService>,
}

struct TauriProgress<R: Runtime> {
    app: AppHandle<R>,
}

impl<R: Runtime> ProgressSink for TauriProgress<R> {
    fn on_progress(&self, event: local_transcribe_core::progress::ProgressEvent) {
        let _ = self.app.emit(PROGRESS_EVENT, &event);
    }
}

#[derive(Default)]
pub struct LocalTranscribePlugin;

impl LocalTranscribePlugin {
    pub fn init<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
        tauri::plugin::Builder::<R>::new("local-transcribe")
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
                ffmpeg_status,
            ])
            .build()
    }
}

fn lock_service_sync<'a>(
    state: &'a State<'_, LocalTranscribeState>,
) -> Result<tokio::sync::MutexGuard<'a, LocalTranscribeService>, String> {
    state
        .service
        .try_lock()
        .map_err(|_| "LocalTranscribe ist beschäftigt — bitte erneut versuchen".into())
}

async fn lock_service_async<'a>(
    state: &'a State<'_, LocalTranscribeState>,
) -> tokio::sync::MutexGuard<'a, LocalTranscribeService> {
    state.service.lock().await
}

#[tauri::command]
fn catalog(state: State<'_, LocalTranscribeState>) -> Result<serde_json::Value, String> {
    let svc = lock_service_sync(&state)?;
    Ok(serde_json::to_value(svc.catalog()).map_err(|e| e.to_string())?)
}

#[tauri::command]
fn hardware_profile(state: State<'_, LocalTranscribeState>) -> Result<serde_json::Value, String> {
    let svc = lock_service_sync(&state)?;
    Ok(serde_json::to_value(svc.hardware_profile()).map_err(|e| e.to_string())?)
}

#[tauri::command]
fn recommend(state: State<'_, LocalTranscribeState>) -> Result<serde_json::Value, String> {
    let svc = lock_service_sync(&state)?;
    Ok(serde_json::to_value(svc.recommend()).map_err(|e| e.to_string())?)
}

#[tauri::command]
async fn status(
    state: State<'_, LocalTranscribeState>,
    engine_id: String,
    configured_path: Option<String>,
) -> Result<serde_json::Value, String> {
    let svc = lock_service_async(&state).await;
    svc.status(&engine_id, configured_path.as_deref()).await
}

#[tauri::command]
async fn install<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, LocalTranscribeState>,
    engine_id: String,
    model_id: String,
) -> Result<serde_json::Value, String> {
    let sink: Arc<dyn ProgressSink> = Arc::new(TauriProgress { app });
    let svc = lock_service_async(&state).await;
    svc.install(&engine_id, &model_id, sink).await
}

#[tauri::command]
async fn update_runtime<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, LocalTranscribeState>,
    engine_id: String,
) -> Result<serde_json::Value, String> {
    let sink: Arc<dyn ProgressSink> = Arc::new(TauriProgress { app });
    let svc = lock_service_async(&state).await;
    svc.update_runtime(&engine_id, sink).await
}

#[tauri::command]
async fn transcribe(
    state: State<'_, LocalTranscribeState>,
    engine_id: String,
    wav_path: String,
    model_id: String,
    language: Option<String>,
    configured_path: Option<String>,
) -> Result<String, String> {
    let svc = lock_service_async(&state).await;
    svc.transcribe(
        &engine_id,
        &wav_path,
        &model_id,
        language.as_deref(),
        configured_path.as_deref(),
    )
    .await
}

#[tauri::command]
async fn check_runtime_updates(
    state: State<'_, LocalTranscribeState>,
    engine_id: String,
) -> Result<serde_json::Value, String> {
    let svc = lock_service_async(&state).await;
    svc.check_runtime_updates(&engine_id).await
}

#[tauri::command]
async fn manage<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, LocalTranscribeState>,
    engine_id: String,
    action: String,
    model_filename: Option<String>,
    configured_path: Option<String>,
) -> Result<serde_json::Value, String> {
    let sink: Arc<dyn ProgressSink> = Arc::new(TauriProgress { app });
    let svc = lock_service_async(&state).await;
    svc
        .manage(
            &engine_id,
            &action,
            model_filename.as_deref(),
            configured_path.as_deref(),
            sink,
        )
        .await
}

#[tauri::command]
fn ffmpeg_status(state: State<'_, LocalTranscribeState>) -> Result<serde_json::Value, String> {
    let svc = lock_service_sync(&state)?;
    Ok(svc.ffmpeg_status())
}

pub fn init<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    LocalTranscribePlugin::init()
}