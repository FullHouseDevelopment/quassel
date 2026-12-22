use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct ProgressEvent {
    pub stage: String,
    pub loaded: u64,
    pub total: Option<u64>,
    pub percent: Option<u32>,
}

pub trait ProgressSink: Send + Sync {
    fn on_progress(&self, event: ProgressEvent);
}

pub struct NullProgress;

impl ProgressSink for NullProgress {
    fn on_progress(&self, _event: ProgressEvent) {}
}

impl<F> ProgressSink for F
where
    F: Fn(ProgressEvent) + Send + Sync,
{
    fn on_progress(&self, event: ProgressEvent) {
        self(event);
    }
}

pub fn emit_progress<S: ProgressSink + ?Sized>(
    sink: &S,
    stage: &str,
    loaded: u64,
    total: Option<u64>,
) {
    let percent = total.map(|t| {
        if t > 0 {
            ((loaded as f64 / t as f64) * 100.0) as u32
        } else {
            0
        }
    });
    sink.on_progress(ProgressEvent {
        stage: stage.to_string(),
        loaded,
        total,
        percent,
    });
}