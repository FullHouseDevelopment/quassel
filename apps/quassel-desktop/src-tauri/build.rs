fn main() {
  if std::path::Path::new("updater.pub").exists() {
    println!("cargo:rustc-cfg=has_updater_pubkey");
  }
  tauri_build::build()
}
