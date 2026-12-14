//! Build-скрипт: встраивает иконку и стандартные сведения Windows PE (VERSIONINFO).

fn main() {
    println!("cargo:rerun-if-changed=../launcher-rs/assets/icon.ico");
    println!("cargo:rerun-if-env-changed=STELLARIA_SKIP_WINRES");
    // Фича `embed-resources` отключена, когда stellaria-loader собирается
    // как зависимость stellaria-launcher (см. Cargo.toml [features]):
    // winres не должен эммитить link-директивы, иначе в линковку лаунчера
    // дублируется resource.lib и link.exe падает с LNK1123/CVT1100.
    if std::env::var_os("CARGO_FEATURE_EMBED_RESOURCES").is_none() {
        return;
    }
    // STELLARIA_SKIP_WINRES=1 — пропустить встраивание ресурсов (нужно для
    // `cargo test` в окружениях, где cvtres/link.exe падают с CVT1100).
    if std::env::var_os("STELLARIA_SKIP_WINRES").is_some() {
        return;
    }
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("../launcher-rs/assets/icon.ico");
        res.set("CompanyName", "Stellaria");
        res.set("FileDescription", "Stellaria Loader");
        res.set("FileVersion", "1.2.1.0");
        res.set("InternalName", "StellariaLoader");
        res.set("LegalCopyright", "MIT License");
        res.set("OriginalFilename", "StellariaLoader.exe");
        res.set("ProductName", "Stellaria Loader");
        res.set("ProductVersion", "1.2.1.0");
        if let Err(e) = res.compile() {
            println!("cargo:warning=winres: {e}");
        }
    }
}
