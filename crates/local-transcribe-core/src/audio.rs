//! Audio-Vorbereitung für Offline-Engines (ffmpeg → 16 kHz mono PCM WAV).

use std::path::{Path, PathBuf};

pub const CONVERTIBLE_EXT: &[&str] = &[
    ".mp3", ".m4a", ".ogg", ".opus", ".webm", ".flac", ".aac", ".wma",
];

/// Sherpa (und andere) lesen nur klassische PCM-WAV-Header (fmt-Subchunk = 16 Bytes).
pub fn wav_pcm_fmt_chunk_size(path: &Path) -> Option<u32> {
    let data = std::fs::read(path).ok()?;
    if data.len() < 44 || &data[0..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return None;
    }
    let mut i = 12usize;
    while i + 8 <= data.len() {
        let id = &data[i..i + 4];
        let size = u32::from_le_bytes(data[i + 4..i + 8].try_into().ok()?) as usize;
        if id == b"fmt " {
            return Some(size as u32);
        }
        i = i.saturating_add(8).saturating_add(size);
        if i % 2 == 1 {
            i += 1;
        }
    }
    None
}

pub fn wav_needs_pcm_normalize(path: &Path) -> bool {
    match wav_pcm_fmt_chunk_size(path) {
        Some(16) => false,
        _ => true,
    }
}

pub fn needs_transcription_prep(path: &str) -> bool {
    let source = Path::new(path);
    let ext = source
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| format!(".{}", s.to_lowercase()))
        .unwrap_or_default();
    if CONVERTIBLE_EXT.contains(&ext.as_str()) {
        return true;
    }
    if ext.eq_ignore_ascii_case(".wav") {
        return source.exists() && wav_needs_pcm_normalize(source);
    }
    false
}

fn temp_wav_path() -> PathBuf {
    std::env::temp_dir().join(format!(
        "quassel_convert_{}_{}.wav",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ))
}

pub fn ffmpeg_to_pcm_wav(
    ffmpeg_exe: &Path,
    source: &Path,
    dest: &Path,
) -> Result<(), String> {
    if !source.exists() {
        return Err(format!("Datei nicht gefunden: {}", source.display()));
    }
    let source_str = source.to_string_lossy();
    let dest_str = dest.to_string_lossy();
    let args = [
        "-hide_banner",
        "-loglevel",
        "error",
        "-i",
        source_str.as_ref(),
        "-ar",
        "16000",
        "-ac",
        "1",
        "-c:a",
        "pcm_s16le",
        "-y",
        dest_str.as_ref(),
    ];
    let mut cmd = std::process::Command::new(ffmpeg_exe);
    cmd.args(&args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let output = cmd
        .output()
        .map_err(|e| format!("ffmpeg nicht gefunden oder Fehler: {}", e))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let err_msg = stderr
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("ffmpeg Konvertierung fehlgeschlagen");
        return Err(format!("ffmpeg Fehler: {}", err_msg.trim()));
    }
    if !dest.is_file() {
        return Err("Konvertierung fehlgeschlagen (keine Ausgabedatei)".into());
    }
    Ok(())
}

/// Liefert `(Pfad, temporär_löschen)` — Engines bekommen immer kompatibles WAV.
pub async fn prepare_transcription_audio(
    source_path: String,
    ffmpeg_exe: &Path,
) -> Result<(String, bool), String> {
    let source = PathBuf::from(&source_path);
    if !needs_transcription_prep(&source_path) {
        return Ok((source_path, false));
    }
    let temp_wav = temp_wav_path();
    ffmpeg_to_pcm_wav(ffmpeg_exe, &source, &temp_wav)?;
    Ok((temp_wav.to_string_lossy().into_owned(), true))
}

pub async fn convert_audio_to_wav(
    data_root: &Path,
    source_path: String,
) -> Result<String, String> {
    let ffmpeg = crate::ffmpeg_runtime::ensure_ffmpeg(data_root, None).await?;
    let (path, _temp) = prepare_transcription_audio(source_path, &ffmpeg).await?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write_minimal_wav(path: &Path, fmt_chunk_size: u32) {
        let mut fmt_payload = vec![0u8; fmt_chunk_size as usize];
        if fmt_chunk_size >= 16 {
            // wFormatTag PCM = 1
            fmt_payload[0] = 1;
        }
        let data_bytes: u32 = 4;
        let mut body = Vec::new();
        body.extend_from_slice(b"fmt ");
        body.extend_from_slice(&fmt_chunk_size.to_le_bytes());
        body.extend_from_slice(&fmt_payload);
        body.extend_from_slice(b"data");
        body.extend_from_slice(&data_bytes.to_le_bytes());
        body.extend_from_slice(&[0u8; 4]);
        let mut f = std::fs::File::create(path).unwrap();
        f.write_all(b"RIFF").unwrap();
        f.write_all(&(4 + body.len() as u32).to_le_bytes()).unwrap();
        f.write_all(b"WAVE").unwrap();
        f.write_all(&body).unwrap();
    }

    #[test]
    fn detect_extensible_wav_needs_normalize() {
        let dir = std::env::temp_dir().join("quassel-wav-fmt-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let classic = dir.join("classic.wav");
        let ext = dir.join("ext.wav");
        write_minimal_wav(&classic, 16);
        write_minimal_wav(&ext, 40);
        assert!(!wav_needs_pcm_normalize(&classic));
        assert!(wav_needs_pcm_normalize(&ext));
        assert!(needs_transcription_prep(ext.to_str().unwrap()));
        assert!(!needs_transcription_prep(classic.to_str().unwrap()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}