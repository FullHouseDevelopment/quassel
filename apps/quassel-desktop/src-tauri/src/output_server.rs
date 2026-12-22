//! Output API Server - GET /last für externe Clients
use axum::{
    extract::State,
    routing::get,
    Json, Router,
};
use serde::Serialize;
use std::sync::Arc;
use tokio::sync::RwLock;

#[derive(Clone, Serialize)]
pub struct LastResult {
    pub text: String,
    pub source: String,
    pub status: String,
}

impl Default for LastResult {
    fn default() -> Self {
        Self {
            text: String::new(),
            source: String::new(),
            status: "no_result".into(),
        }
    }
}

pub type LastResultState = Arc<RwLock<Option<LastResult>>>;

pub fn create_state() -> LastResultState {
    Arc::new(RwLock::new(None))
}

pub async fn last_handler(State(state): State<LastResultState>) -> Json<LastResult> {
    let result = state.read().await.clone().unwrap_or_default();
    Json(result)
}

pub async fn run_server(port: u16, state: LastResultState) {
    let app = Router::new()
        .route("/last", get(last_handler))
        .with_state(state);

    let addr = format!("127.0.0.1:{}", port);
    let listener = tokio::net::TcpListener::bind(&addr).await;
    match listener {
        Ok(l) => {
            log::info!("Output API listening on http://127.0.0.1:{}/last", port);
            axum::serve(l, app).await.ok();
        }
        Err(e) => {
            log::warn!("Output API could not bind to port {}: {}", port, e);
        }
    }
}
