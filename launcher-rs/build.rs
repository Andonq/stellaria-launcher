//! Build-скрипт: встраивает иконку приложения и базовые сведения о версии
//! в exe (ресурс Windows). Иконка генерируется `scripts/make-icon.ts`.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("FileDescription", "Stellaria Launcher");
        res.set("FileVersion", "0.1.0.0");
        res.set("ProductName", "Stellaria Launcher");
        res.set("ProductVersion", "0.1.0.0");
        if let Err(e) = res.compile() {
            // Не фатально: лаунчер работает и без иконки в проводнике.
            println!("cargo:warning=winres: {e}");
        }
    }
}