//! Build-скрипт: встраивает иконку и стандартные сведения Windows PE (VERSIONINFO).

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("CompanyName", "Stellaria");
        res.set("FileDescription", "Stellaria Launcher");
        res.set("FileVersion", "1.2.1.0");
        res.set("InternalName", "StellariaLauncher");
        res.set("LegalCopyright", "MIT License");
        res.set("OriginalFilename", "StellariaLauncher.exe");
        res.set("ProductName", "Stellaria Launcher");
        res.set("ProductVersion", "1.2.1.0");
        if let Err(e) = res.compile() {
            println!("cargo:warning=winres: {e}");
        }
    }
}
