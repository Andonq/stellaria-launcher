//! Удаление сборок: каталог инстанса + запись в «Приложения и возможности»
//! Windows (`HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall`).
//!
//! Каждая установленная сборка регистрируется как программа с `UninstallString`
//! вида `"<путь к launcher.exe>" --uninstall-modpack <slug>` — так её можно
//! удалить через «Параметры Windows» («Приложения и возможности»), как обычную
//! программу. Тихое удаление по этому флагу аргумента выполняет `main()`.
//!
//! Реестр правится через `reg.exe` (без новых зависимостей); для записи и
//! удаления записи нужны права только текущего пользователя (HKCU).

use std::fs;
use std::path::Path;

use crate::config;

/// Валидное имя инстанса: без разделителей и `..` (защита от path traversal).
pub fn is_safe_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 128
        && !slug.contains('/')
        && !slug.contains('\\')
        && !slug.contains("..")
        && slug
            .chars()
            .all(|c| !c.is_control() && !matches!(c, ':' | '*' | '?' | '<' | '>' | '|'))
}

fn uninstall_key(slug: &str) -> String {
    format!(
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Stellaria-{slug}"
    )
}

/// Запустить `reg.exe` без консольного окна. `true` — команда завершилась успешно.
#[cfg(windows)]
fn run_reg(args: &[&str]) -> bool {
    use std::os::windows::process::CommandExt;
    match std::process::Command::new("reg")
        .args(args)
        .creation_flags(0x0800_0000 /* CREATE_NO_WINDOW */)
        .status()
    {
        Ok(s) => s.success(),
        Err(_) => false,
    }
}

/// Зарегистрировать сборку в «Приложения и возможности» Windows.
/// Повторный вызов безопасен (ключ перезаписывается при обновлении сборки).
pub fn register_instance(display_name: &str, slug: &str, version: &str, instance_dir: &Path) {
    #[cfg(windows)]
    {
        if !is_safe_slug(slug) {
            return;
        }
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let name = display_name.replace('"', "'");
        let key = uninstall_key(slug);
        let exe_str = exe.display().to_string();
        let install_loc = instance_dir.display().to_string();
        let uninstall_cmd = format!("\"{exe_str}\" --uninstall-modpack {slug}");
        let values: [(&str, &str); 7] = [
            ("DisplayName", &name),
            ("DisplayVersion", version),
            ("Publisher", "Stellaria"),
            ("InstallLocation", &install_loc),
            ("DisplayIcon", &exe_str),
            ("UninstallString", &uninstall_cmd),
            ("NoRepair", "1"),
        ];
        for (vname, vdata) in values {
            run_reg(&["add", &key, "/v", vname, "/d", vdata, "/f"]);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (display_name, slug, version, instance_dir);
    }
}

/// Убрать запись сборки из «Приложения и возможности» Windows.
pub fn unregister_instance(slug: &str) {
    #[cfg(windows)]
    {
        if !is_safe_slug(slug) {
            return;
        }
        let key = uninstall_key(slug);
        run_reg(&["delete", &key, "/f"]);
    }
    #[cfg(not(windows))]
    {
        let _ = slug;
    }
}

/// Удалить запись о наигранном времени сборки из `playtime.json`.
fn remove_playtime_entry(slug: &str) {
    let path = config::get_data_dir().join("playtime.json");
    let Ok(text) = fs::read_to_string(&path) else {
        return;
    };
    let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&text) else {
        return;
    };
    let Some(obj) = val.as_object_mut() else {
        return;
    };
    if obj.remove(slug).is_none() {
        return;
    }
    if let Ok(pretty) = serde_json::to_string_pretty(&val) {
        let _ = fs::write(&path, pretty);
    }
}

/// Полностью удалить установленную сборку: каталог `instances/<slug>`,
/// запись о наигранном времени и запись в «Приложения и возможности».
pub fn delete_instance(slug: &str) -> Result<(), String> {
    if !is_safe_slug(slug) {
        return Err("Некорректное имя сборки".to_string());
    }
    let inst = config::get_instances_dir().join(slug);
    if !inst.is_dir() {
        return Err("Сборка не установлена".to_string());
    }
    fs::remove_dir_all(&inst)
        .map_err(|e| format!("Не удалось удалить файлы сборки: {e}"))?;
    remove_playtime_entry(slug);
    unregister_instance(slug);
    Ok(())
}