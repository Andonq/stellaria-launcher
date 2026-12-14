export class ApiError extends Error {
  status: number;
  data: unknown;

  constructor(message: string, status: number, data: unknown) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.data = data;
  }
}

export interface ApiRequestOptions extends Omit<RequestInit, "body"> {
  json?: unknown;
  body?: BodyInit | null;
}

export async function api<T = Record<string, unknown>>(
  path: string,
  opts: ApiRequestOptions = {}
): Promise<T> {
  const headers = new Headers(opts.headers);
  let body: BodyInit | null | undefined = opts.body;
  const { json: jsonPayload, ...rest } = opts;

  if (jsonPayload !== undefined) {
    headers.set("Content-Type", "application/json");
    body = JSON.stringify(jsonPayload);
  }

  let res: Response;
  try {
    res = await fetch(path, { ...rest, headers, body });
  } catch {
    throw new Error(
      "Потеряна связь с процессом лаунчера. Закройте окно и запустите start_launcher.bat заново."
    );
  }

  const txt = await res.text();
  let data: unknown = {};
  try {
    data = txt ? JSON.parse(txt) : {};
  } catch {
    data = { detail: txt };
  }

  if (!res.ok) {
    const detail =
      typeof data === "object" && data !== null && "detail" in data
        ? String((data as { detail: unknown }).detail)
        : `HTTP ${res.status}`;
    throw new ApiError(detail, res.status, data);
  }

  return data as T;
}

export function fmtBytes(bytes: number | undefined | null): string {
  if (!bytes) return "0 Б";
  const units = ["Б", "КБ", "МБ", "ГБ"];
  let i = 0;
  let v = bytes;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toFixed(i === 0 ? 0 : 1)} ${units[i]}`;
}

export function fmtShortDate(iso: string | undefined | null): string {
  if (!iso) return "";
  try {
    return new Date(iso).toLocaleDateString("ru-RU", {
      day: "numeric",
      month: "short",
    });
  } catch {
    return "";
  }
}

export function newsTagClass(tag: string | undefined | null): string {
  const t = String(tag ?? "").toUpperCase();
  if (t.includes("СБОР") || t.includes("МОД")) return "tag-pack";
  if (t.includes("ВАЖН") || t.includes("СЕРВ")) return "tag-warn";
  if (t.includes("ИНФ")) return "tag-info";
  return "";
}

export function fmtPlaytime(seconds: number | undefined | null): string {
  if (!seconds || seconds <= 0) return "0 мин";
  const totalMin = Math.floor(seconds / 60);
  if (totalMin < 1) return "< 1 мин";
  if (totalMin < 60) return `${totalMin} мин`;
  const h = Math.floor(totalMin / 60);
  const m = totalMin % 60;
  return m > 0 ? `${h} ч ${m} мин` : `${h} ч`;
}
