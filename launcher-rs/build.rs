//! Build-скрипт: встраивает иконку приложения, сведения о версии в exe
//! и упаковывает собранный UI (`../launcher/ui`) прямо внутрь бинарника
//! (single-file standalone exe без внешней папки `ui/`).

use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

fn mime_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("html") => "text/html; charset=utf-8",
        Some("js") | Some("mjs") => "application/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("svg") => "image/svg+xml",
        Some("ico") => "image/x-icon",
        Some("json") => "application/json",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn collect_files(root: &Path, cur: &Path, out: &mut Vec<(String, PathBuf, &'static str)>) {
    let Ok(entries) = fs::read_dir(cur) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            collect_files(root, &p, out);
        } else if p.is_file() {
            if let Ok(rel) = p.strip_prefix(root) {
                let norm = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push((norm, p.clone(), mime_for(&p)));
            }
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=../launcher/ui");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let ui_root = manifest_dir.join("..").join("launcher").join("ui");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let dest = out_dir.join("embedded_ui.rs");

    let mut files = Vec::new();
    if ui_root.is_dir() {
        let abs_root = fs::canonicalize(&ui_root).unwrap_or(ui_root);
        collect_files(&abs_root, &abs_root, &mut files);
    }

    let mut code = String::from(
        "pub fn get_embedded_ui(rel_path: &str) -> Option<(&'static [u8], &'static str)> {\n    match rel_path {\n",
    );
    for (rel, abs, mime) in &files {
        let abs_str = abs.to_string_lossy();
        code.push_str(&format!(
            "        {rel:?} => Some((include_bytes!(r#\"{abs_str}\"#), {mime:?})),\n"
        ));
    }
    code.push_str("        _ => None,\n    }\n}\n");

    let mut f = fs::File::create(&dest).expect("create embedded_ui.rs");
    f.write_all(code.as_bytes()).expect("write embedded_ui.rs");

    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("FileDescription", "Stellaria Launcher");
        res.set("FileVersion", "1.0.0.0");
        res.set("ProductName", "Stellaria Launcher");
        res.set("ProductVersion", "1.0.0.0");
        if let Err(e) = res.compile() {
            println!("cargo:warning=winres: {e}");
        }
    }
}
