use crate::engine::{TranscriptionEngine, ENGINE_SHERPA, ENGINE_WHISPER};
use crate::engines::sherpa::SherpaEngine;
use crate::engines::WhisperEngineAdapter;

pub struct EngineRegistry {
    whisper: WhisperEngineAdapter,
    sherpa: SherpaEngine,
}

impl Default for EngineRegistry {
    fn default() -> Self {
        Self {
            whisper: WhisperEngineAdapter,
            sherpa: SherpaEngine,
        }
    }
}

impl EngineRegistry {
    pub fn get(&self, engine_id: &str) -> Option<&dyn TranscriptionEngine> {
        match engine_id {
            ENGINE_WHISPER => Some(&self.whisper),
            ENGINE_SHERPA => Some(&self.sherpa),
            _ => None,
        }
    }
}