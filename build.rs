//! Вбудовує в exe іконку, маніфест і інформацію про версію (видно у
//! властивостях файлу та Диспетчері задач).

fn main() {
    println!("cargo:rerun-if-changed=resources/app.manifest");
    println!("cargo:rerun-if-changed=assets/RevolveSwitch.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resources = winresource::WindowsResource::new();
    resources
        .set_icon("assets/RevolveSwitch.ico")
        .set_manifest_file("resources/app.manifest")
        .set("ProductName", "RevolveSwitch")
        .set("FileDescription", "RevolveSwitch keyboard layout switcher")
        .set("LegalCopyright", "(c) 2016-2026 Piasecki V.B. MIT License")
        .set("OriginalFilename", "revolve-switch.exe");
    resources
        .compile()
        .expect("не вдалося вбудувати ресурси Windows (потрібен Windows SDK з Visual Studio)");
}
