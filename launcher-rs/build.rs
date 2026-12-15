//! Build-скрипт: встраивает иконку и стандартные сведения Windows PE (VERSIONINFO).

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-env-changed=STELLARIA_SKIP_WINRES");
    // STELLARIA_SKIP_WINRES=1 — пропустить встраивание ресурсов (нужно для
    // `cargo test` в окружениях, где cvtres/link.exe падают с CVT1100).
    if std::env::var_os("STELLARIA_SKIP_WINRES").is_some() {
        return;
    }
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("CompanyName", "Stellaria");
        res.set("FileDescription", "Stellaria Launcher");
        res.set("FileVersion", "1.2.6.0");
        res.set("InternalName", "StellariaLauncher");
        res.set("LegalCopyright", "MIT License");
        res.set("OriginalFilename", "StellariaLauncher.exe");
        res.set("ProductName", "Stellaria Launcher");
        res.set("ProductVersion", "1.2.6.0");
        if let Err(e) = res.compile() {
            println!("cargo:warning=winres: {e}");
        }
    }
}
