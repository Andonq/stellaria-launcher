/** Зимняя/новогодняя тема: режимы, сезон и персист в localStorage. */

export type WinterThemeMode = "auto" | "on" | "off";

const MODE_KEY = "stellaria_winter_theme";
const SNOW_KEY = "stellaria_winter_snow";

/** Тема активна «по сезону» в декабре–феврале. */
export function isWinterSeason(date: Date = new Date()): boolean {
  const month = date.getMonth();
  return month === 11 || month === 0 || month === 1;
}

export function resolveWinterActive(
  mode: WinterThemeMode,
  date: Date = new Date()
): boolean {
  if (mode === "on") return true;
  if (mode === "off") return false;
  return isWinterSeason(date);
}

export function readWinterThemeMode(): WinterThemeMode {
  try {
    const v = localStorage.getItem(MODE_KEY);
    if (v === "on" || v === "off" || v === "auto") return v;
  } catch {}
  return "auto";
}

export function writeWinterThemeMode(mode: WinterThemeMode): void {
  try {
    localStorage.setItem(MODE_KEY, mode);
  } catch {}
}

export function readSnowfallEnabled(): boolean {
  try {
    return localStorage.getItem(SNOW_KEY) !== "0";
  } catch {}
  return true;
}

export function writeSnowfallEnabled(on: boolean): void {
  try {
    localStorage.setItem(SNOW_KEY, on ? "1" : "0");
  } catch {}
}