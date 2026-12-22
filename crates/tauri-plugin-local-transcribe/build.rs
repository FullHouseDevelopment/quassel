const CARGO_MANIFEST_DIR: &str = env!("CARGO_MANIFEST_DIR");

fn main() {
    tauri_plugin::Builder::new(CARGO_MANIFEST_DIR).build();
}