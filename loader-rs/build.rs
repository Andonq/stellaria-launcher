//! Build-скрипт: встраивает иконку и стандартные сведения Windows PE (VERSIONINFO).

fn main() {
    println!("cargo:rerun-if-changed=../launcher-rs/assets/icon.ico");
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("../launcher-rs/assets/icon.ico");
        res.set("CompanyName", "Stellaria");
        res.set("FileDescription", "Stellaria Loader");
        res.set("FileVersion", "1.0.3.0");
        res.set("InternalName", "StellariaLoader");
        res.set("LegalCopyright", "MIT License");
        res.set("OriginalFilename", "StellariaLoader.exe");
        res.set("ProductName", "Stellaria Loader");
        res.set("ProductVersion", "1.0.3.0");
        if let Err(e) = res.compile() {
            println!("cargo:warning=winres: {e}");
        }
    }
}
