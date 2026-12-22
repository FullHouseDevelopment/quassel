//! Integration: mic-style extensible WAV → ffmpeg prep → Sherpa.
use local_transcribe_core::audio;
use local_transcribe_core::engines::sherpa::SherpaEngine;
use local_transcribe_core::engine::TranscriptionEngine;
use std::path::PathBuf;

#[tokio::test]
#[ignore = "needs QUASSEL_DATA_ROOT, QUASSEL_EXT_WAV, ffmpeg"]
async fn service_path_transcribes_extensible_wav() {
    let data_root = PathBuf::from(
        std::env::var("QUASSEL_DATA_ROOT").expect("QUASSEL_DATA_ROOT"),
    );
    let ext_wav = std::env::var("QUASSEL_EXT_WAV").expect("QUASSEL_EXT_WAV");
    assert!(audio::needs_transcription_prep(&ext_wav));

    let ffmpeg =
        local_transcribe_core::ffmpeg_runtime::ensure_ffmpeg(&data_root, None).await.expect("ffmpeg");
    let (prepared, cleanup) =
        audio::prepare_transcription_audio(ext_wav, &ffmpeg).await.expect("prep");
    let fmt = audio::wav_pcm_fmt_chunk_size(PathBuf::from(&prepared).as_path());
    assert_eq!(fmt, Some(16), "prepared wav should be classic PCM");

    let engine = SherpaEngine;
    let text = engine
        .transcribe(
            &data_root,
            &prepared,
            "parakeet-tdt-0.6b-en-int8",
            None,
        )
        .await
        .expect("sherpa transcribe");
    assert!(!text.is_empty(), "empty transcript");
    eprintln!("transcript: {text}");
    if cleanup {
        let _ = tokio::fs::remove_file(&prepared).await;
    }
}