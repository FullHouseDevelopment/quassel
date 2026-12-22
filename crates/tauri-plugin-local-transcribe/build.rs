const COMMANDS: &[&str] = &[
    "catalog",
    "hardware_profile",
    "recommend",
    "status",
    "install",
    "update_runtime",
    "transcribe",
    "check_runtime_updates",
    "manage",
    "ffmpeg_status",
];

fn main() {
    tauri_plugin::Builder::new(COMMANDS).build();
}