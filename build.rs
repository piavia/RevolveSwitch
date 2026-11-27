//! Вбудовує в exe значок (малюється кодом у `src/app_icon.rs`), маніфест і
//! інформацію про версію (видно у властивостях файлу та Диспетчері задач).

#[path = "src/app_icon.rs"]
mod app_icon;

fn main() {
    println!("cargo:rerun-if-changed=resources/app.manifest");
    println!("cargo:rerun-if-changed=src/app_icon.rs");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out_dir = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    let icon = out_dir.join("RevolveSwitch.ico");
    std::fs::write(&icon, app_icon::ico(&app_icon::SIZES)).expect("не вдалося записати значок");

    let mut resources = winresource::WindowsResource::new();
    resources
        .set_icon(icon.to_str().expect("шлях OUT_DIR не в UTF-8"))
        .set_manifest_file("resources/app.manifest")
        .set("ProductName", "RevolveSwitch")
        .set("FileDescription", "RevolveSwitch keyboard layout switcher")
        .set("LegalCopyright", "(c) 2016-2026 Piasecki V.B. MIT License")
        .set("OriginalFilename", "revolve-switch.exe");
    resources
        .compile()
        .expect("не вдалося вбудувати ресурси Windows (потрібен Windows SDK з Visual Studio)");
}
