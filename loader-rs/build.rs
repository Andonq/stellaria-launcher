fn main() {
    println!("cargo:rerun-if-changed=../launcher-rs/assets/icon.ico");
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("../launcher-rs/assets/icon.ico");
        res.set("FileDescription", "Stellaria Loader");
        res.set("FileVersion", "1.0.2.0");
        res.set("ProductName", "Stellaria Loader");
        res.set("ProductVersion", "1.0.2.0");
        if let Err(e) = res.compile() {
            println!("cargo:warning=winres: {e}");
        }
    }
}
