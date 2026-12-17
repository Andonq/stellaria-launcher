// Деплой собранного UI (launcher/ui) туда, где лаунчер реально запускается:
//  1) Установленная копия — по умолчанию D:\Stellaria\ui (переопределяется
//     переменной окружения STELLARIA_HOME).
//  2) Дев-сборка — target\release\ui, если она существует (exe читает ui\
//     рядом с собой через resolve_ui_dir).
// Запускать после `vite build`: npm run build:ui делает это автоматически.
import { cpSync, existsSync, rmSync, readdirSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const src = path.join(root, "launcher", "ui");

if (!existsSync(src) || !existsSync(path.join(src, "index.html"))) {
  console.error(`[deploy-ui] UI не найден: ${src} — сначала выполни vite build.`);
  process.exit(1);
}

const targets = [];
const home = process.env.STELLARIA_HOME || "D:\\Stellaria";
if (existsSync(home)) targets.push(path.join(home, "ui"));
const releaseDir = path.join(root, "target", "release");
if (existsSync(releaseDir)) targets.push(path.join(releaseDir, "ui"));

if (targets.length === 0) {
  console.warn(`[deploy-ui] Нет целевых папок (проверил: ${home}, ${releaseDir}).`);
  process.exit(0);
}

for (const dest of targets) {
  try {
    // Зеркальное копирование: чистим старую сборку целиком, чтобы не
    // копить устаревшие чанки со старыми хэшами.
    rmSync(dest, { recursive: true, force: true });
    cpSync(src, dest, { recursive: true });
    const chunksDir = path.join(dest, "chunks");
    const js = existsSync(chunksDir)
      ? readdirSync(chunksDir).filter((f) => f.endsWith(".js")).join(", ")
      : "—";
    console.log(`[deploy-ui] ${src} -> ${dest} (js: ${js})`);
  } catch (err) {
    console.error(`[deploy-ui] Не удалось задеплоить в ${dest}: ${err.message}`);
    process.exitCode = 1;
  }
}