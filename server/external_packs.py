from __future__ import annotations

import io
import json
import re
import zipfile
from pathlib import Path, PurePosixPath
from typing import Any
from urllib.parse import urlparse

import httpx
from fastapi import HTTPException
from PIL import Image

MODRINTH_API = "https://api.modrinth.com/v2"
CURSEFORGE_API = "https://api.curseforge.com/v1"
USER_AGENT = "StellariaLauncher/1.0"

_MODRINTH_URL_RE = re.compile(
    r"modrinth\.com/(?:modpack|project)/([A-Za-z0-9_-]+)(?:/version/([A-Za-z0-9._-]+))?",
    re.IGNORECASE,
)
_CURSEFORGE_URL_RE = re.compile(
    r"curseforge\.com/minecraft/modpacks/([A-Za-z0-9_-]+)(?:/files/(\d+))?",
    re.IGNORECASE,
)


def parse_modrinth_ref(query: str) -> tuple[str, str | None]:
    q = query.strip()
    if not q:
        raise HTTPException(status_code=400, detail="Укажите ссылку, slug или ID сборки Modrinth")
    m = _MODRINTH_URL_RE.search(q)
    if m:
        return m.group(1), m.group(2)
    # Strip trailing slashes if user pasted an unknown path or plain slug
    clean = q.strip("/").split("/")[-1]
    return clean, None


def parse_curseforge_ref(query: str) -> tuple[int | None, str | None, int | None]:
    q = query.strip()
    if not q:
        raise HTTPException(status_code=400, detail="Укажите ссылку, slug или ID сборки CurseForge")
    if q.isdigit():
        return int(q), None, None
    m = _CURSEFORGE_URL_RE.search(q)
    if m:
        slug = m.group(1)
        file_id = int(m.group(2)) if m.group(2) else None
        return None, slug, file_id
    clean = q.strip("/").split("/")[-1]
    if clean.isdigit():
        return int(clean), None, None
    return None, clean, None


def _safe_rel_posix(raw: str) -> PurePosixPath | None:
    norm = raw.replace("\\", "/").strip().lstrip("/")
    if not norm:
        return None
    pure = PurePosixPath(norm)
    if pure.is_absolute() or ".." in pure.parts or any(p in ("", ".") for p in pure.parts):
        return None
    return pure


async def download_bytes(url: str, headers: dict[str, str] | None = None, timeout: float = 120.0) -> bytes:
    req_headers = {"User-Agent": USER_AGENT, **(headers or {})}
    async with httpx.AsyncClient(follow_redirects=True, timeout=timeout) as client:
        resp = await client.get(url, headers=req_headers)
        if resp.status_code >= 400:
            raise HTTPException(status_code=502, detail=f"Ошибка скачивания ({resp.status_code}): {url}")
        return resp.content


async def download_and_save_icon(url: str, pack_dir: Path) -> str | None:
    if not url:
        return None
    try:
        raw = await download_bytes(url, timeout=20.0)
        return save_validated_icon_bytes(raw, pack_dir)
    except Exception:
        return None


def save_validated_icon_bytes(raw: bytes, pack_dir: Path) -> str:
    if len(raw) > 4 * 1024 * 1024:
        raise HTTPException(status_code=400, detail="Аватарка слишком большая (макс. 4 МБ)")
    try:
        img = Image.open(io.BytesIO(raw))
        img.verify()
        img = Image.open(io.BytesIO(raw))
    except Exception:
        raise HTTPException(status_code=400, detail="Файл не является корректным изображением")

    fmt = (img.format or "PNG").upper()
    ext_map = {"PNG": ".png", "JPEG": ".jpg", "JPG": ".jpg", "WEBP": ".webp"}
    ext = ext_map.get(fmt, ".png")

    pack_dir.mkdir(parents=True, exist_ok=True)
    for old in pack_dir.glob("icon.*"):
        old.unlink(missing_ok=True)

    icon_name = f"icon{ext}"
    if ext == ".png" and fmt not in ext_map:
        buf = io.BytesIO()
        img.convert("RGBA").save(buf, format="PNG")
        (pack_dir / icon_name).write_bytes(buf.getvalue())
    else:
        (pack_dir / icon_name).write_bytes(raw)
    return icon_name


# ---------------- Modrinth ----------------

async def lookup_modrinth_pack(query: str) -> dict[str, Any]:
    ref, preferred_ver = parse_modrinth_ref(query)
    headers = {"User-Agent": USER_AGENT}
    async with httpx.AsyncClient(follow_redirects=True, timeout=25.0) as client:
        p_resp = await client.get(f"{MODRINTH_API}/project/{ref}", headers=headers)
        if p_resp.status_code == 404:
            raise HTTPException(status_code=404, detail=f"Сборка «{ref}» не найдена на Modrinth")
        if p_resp.status_code >= 400:
            raise HTTPException(status_code=502, detail=f"Ошибка Modrinth API: HTTP {p_resp.status_code}")
        project = p_resp.json()
        if project.get("project_type") != "modpack":
            raise HTTPException(
                status_code=400,
                detail=f"Проект «{project.get('title', ref)}» не является сборкой (type={project.get('project_type')})",
            )

        v_resp = await client.get(f"{MODRINTH_API}/project/{project['id']}/version", headers=headers)
        if v_resp.status_code >= 400:
            raise HTTPException(status_code=502, detail="Не удалось получить список версий Modrinth")
        versions_raw = v_resp.json()

    versions: list[dict[str, Any]] = []
    for v in versions_raw[:30]:
        files = v.get("files") or []
        mrpack = next((f for f in files if str(f.get("filename", "")).endswith(".mrpack")), files[0] if files else None)
        if not mrpack or not mrpack.get("url"):
            continue
        versions.append(
            {
                "id": v["id"],
                "name": v.get("name") or v.get("version_number") or v["id"],
                "version_number": v.get("version_number") or "",
                "game_versions": v.get("game_versions") or [],
                "loaders": v.get("loaders") or [],
                "date_published": v.get("date_published") or "",
                "download_url": mrpack["url"],
            }
        )

    if not versions:
        raise HTTPException(status_code=400, detail="У этой сборки Modrinth нет доступных .mrpack версий")

    return {
        "provider": "modrinth",
        "project_id": project["id"],
        "slug": project.get("slug") or project["id"].lower(),
        "name": project.get("title") or project.get("slug") or "Modrinth Pack",
        "description": project.get("description") or "",
        "icon_url": project.get("icon_url") or "",
        "source_url": f"https://modrinth.com/modpack/{project.get('slug') or project['id']}",
        "preferred_version_id": preferred_ver or versions[0]["id"],
        "versions": versions,
    }


def _mrpack_loader_from_deps(deps: dict[str, str]) -> tuple[str, str]:
    if "fabric-loader" in deps:
        return "fabric", deps["fabric-loader"]
    if "neoforge" in deps:
        return "neoforge", deps["neoforge"]
    if "forge" in deps:
        return "forge", deps["forge"]
    if "quilt-loader" in deps:
        return "quilt", deps["quilt-loader"]
    return "vanilla", ""


def parse_mrpack_bytes(raw_zip: bytes) -> dict[str, Any]:
    try:
        zf = zipfile.ZipFile(io.BytesIO(raw_zip))
    except zipfile.BadZipFile:
        raise HTTPException(status_code=400, detail="Некорректный .mrpack архив")

    with zf:
        if "modrinth.index.json" not in zf.namelist():
            raise HTTPException(status_code=400, detail="В архиве отсутствует modrinth.index.json")
        index = json.loads(zf.read("modrinth.index.json").decode("utf-8"))

        deps = index.get("dependencies") or {}
        mc_version = str(deps.get("minecraft") or "").strip()
        if not mc_version:
            raise HTTPException(status_code=400, detail="В modrinth.index.json не указана версия Minecraft")
        loader, loader_version = _mrpack_loader_from_deps(deps)

        external_files: list[dict[str, Any]] = []
        for entry in index.get("files") or []:
            env = entry.get("env") or {}
            if env.get("client") == "unsupported":
                continue
            rel = _safe_rel_posix(str(entry.get("path") or ""))
            downloads = [str(u) for u in (entry.get("downloads") or []) if u]
            if not rel or not downloads:
                continue
            hashes = entry.get("hashes") or {}
            external_files.append(
                {
                    "path": rel.as_posix(),
                    "url": downloads[0],
                    "fallback_urls": downloads[1:],
                    "sha1": str(hashes.get("sha1") or ""),
                    "sha512": str(hashes.get("sha512") or ""),
                    "size": int(entry.get("fileSize") or 0),
                }
            )

        overrides: dict[str, bytes] = {}
        for prefix in ("overrides/", "client-overrides/"):
            for info in zf.infolist():
                if info.is_dir():
                    continue
                norm = info.filename.replace("\\", "/").lstrip("/")
                if not norm.startswith(prefix):
                    continue
                rel = _safe_rel_posix(norm[len(prefix) :])
                if rel:
                    overrides[rel.as_posix()] = zf.read(info)

    return {
        "name": str(index.get("name") or "Modrinth Pack"),
        "mc_version": mc_version,
        "loader": loader,
        "loader_version": loader_version,
        "external_files": external_files,
        "overrides": overrides,
    }


# ---------------- CurseForge ----------------

def _require_cf_key(api_key: str) -> dict[str, str]:
    key = api_key.strip()
    if not key:
        raise HTTPException(
            status_code=400,
            detail="Не задан CurseForge API Key. Получите бесплатный ключ на console.curseforge.com и сохраните его в разделе «Настройки и Деплой».",
        )
    return {"x-api-key": key, "User-Agent": USER_AGENT, "Accept": "application/json"}


def _cf_loader_from_manifest(mod_loaders: list[dict[str, Any]]) -> tuple[str, str]:
    if not mod_loaders:
        return "vanilla", ""
    primary = next((m for m in mod_loaders if m.get("primary")), mod_loaders[0])
    raw_id = str(primary.get("id") or "")
    for prefix, loader_name in (
        ("neoforge-", "neoforge"),
        ("forge-", "forge"),
        ("fabric-", "fabric"),
        ("quilt-", "quilt"),
    ):
        if raw_id.lower().startswith(prefix):
            return loader_name, raw_id[len(prefix) :]
    return "vanilla", ""


def _cf_fallback_cdn_url(file_id: int, file_name: str) -> str:
    major = file_id // 1000
    minor = file_id % 1000
    return f"https://edge.forgecdn.net/files/{major}/{minor}/{file_name}"


async def lookup_curseforge_pack(query: str, api_key: str) -> dict[str, Any]:
    headers = _require_cf_key(api_key)
    mod_id, slug, preferred_file_id = parse_curseforge_ref(query)

    async with httpx.AsyncClient(follow_redirects=True, timeout=25.0) as client:
        mod_obj: dict[str, Any] | None = None
        if mod_id is not None:
            resp = await client.get(f"{CURSEFORGE_API}/mods/{mod_id}", headers=headers)
            if resp.status_code == 403:
                raise HTTPException(status_code=400, detail="CurseForge API отклонил ключ (403 Forbidden)")
            if resp.status_code == 404:
                raise HTTPException(status_code=404, detail=f"Сборка #{mod_id} не найдена на CurseForge")
            if resp.status_code >= 400:
                raise HTTPException(status_code=502, detail=f"Ошибка CurseForge API: HTTP {resp.status_code}")
            mod_obj = resp.json().get("data")
        else:
            resp = await client.get(
                f"{CURSEFORGE_API}/mods/search",
                params={"gameId": 432, "classId": 4471, "slug": slug},
                headers=headers,
            )
            if resp.status_code == 403:
                raise HTTPException(status_code=400, detail="CurseForge API отклонил ключ (403 Forbidden)")
            if resp.status_code >= 400:
                raise HTTPException(status_code=502, detail=f"Ошибка CurseForge API: HTTP {resp.status_code}")
            results = resp.json().get("data") or []
            if not results:
                raise HTTPException(status_code=404, detail=f"Сборка «{slug}» не найдена на CurseForge")
            mod_obj = results[0]

        if not mod_obj:
            raise HTTPException(status_code=404, detail="Сборка не найдена на CurseForge")

        resolved_id = int(mod_obj["id"])
        f_resp = await client.get(
            f"{CURSEFORGE_API}/mods/{resolved_id}/files",
            params={"pageSize": 30},
            headers=headers,
        )
        if f_resp.status_code >= 400:
            raise HTTPException(status_code=502, detail="Не удалось получить список версий CurseForge")
        files_raw = f_resp.json().get("data") or []

    versions: list[dict[str, Any]] = []
    for f in files_raw:
        fid = int(f["id"])
        dl = f.get("downloadUrl") or _cf_fallback_cdn_url(fid, f.get("fileName") or "modpack.zip")
        versions.append(
            {
                "id": str(fid),
                "name": f.get("displayName") or f.get("fileName") or str(fid),
                "version_number": f.get("fileName") or str(fid),
                "game_versions": [v for v in (f.get("gameVersions") or []) if v and v[0].isdigit()],
                "loaders": [
                    v.lower()
                    for v in (f.get("gameVersions") or [])
                    if v.lower() in ("fabric", "forge", "neoforge", "quilt")
                ],
                "date_published": f.get("fileDate") or "",
                "download_url": dl,
            }
        )

    if not versions:
        raise HTTPException(status_code=400, detail="У этой сборки CurseForge нет доступных файлов")

    logo = mod_obj.get("logo") or {}
    links = mod_obj.get("links") or {}
    return {
        "provider": "curseforge",
        "project_id": str(mod_obj["id"]),
        "slug": mod_obj.get("slug") or f"cf-{mod_obj['id']}",
        "name": mod_obj.get("name") or f"CurseForge #{mod_obj['id']}",
        "description": mod_obj.get("summary") or "",
        "icon_url": logo.get("url") or logo.get("thumbnailUrl") or "",
        "source_url": links.get("websiteUrl") or f"https://www.curseforge.com/minecraft/modpacks/{mod_obj.get('slug', '')}",
        "preferred_version_id": str(preferred_file_id) if preferred_file_id else versions[0]["id"],
        "versions": versions,
    }


async def resolve_curseforge_manifest(manifest_dict: dict[str, Any], api_key: str) -> list[dict[str, Any]]:
    file_refs = [f for f in (manifest_dict.get("files") or []) if f.get("fileID")]
    if not file_refs:
        return []

    headers = _require_cf_key(api_key)
    file_ids = [int(f["fileID"]) for f in file_refs]
    resolved_by_id: dict[int, dict[str, Any]] = {}

    async with httpx.AsyncClient(follow_redirects=True, timeout=40.0) as client:
        for i in range(0, len(file_ids), 100):
            batch = file_ids[i : i + 100]
            resp = await client.post(
                f"{CURSEFORGE_API}/mods/files",
                json={"fileIds": batch},
                headers=headers,
            )
            if resp.status_code == 403:
                raise HTTPException(status_code=400, detail="CurseForge API отклонил ключ (403 Forbidden)")
            if resp.status_code >= 400:
                raise HTTPException(status_code=502, detail=f"Ошибка CurseForge API при получении файлов: HTTP {resp.status_code}")
            for item in resp.json().get("data") or []:
                resolved_by_id[int(item["id"])] = item

    external_files: list[dict[str, Any]] = []
    for fid in file_ids:
        item = resolved_by_id.get(fid)
        if not item:
            continue
        fname = Path(str(item.get("fileName") or f"{fid}.jar")).name
        dl_url = item.get("downloadUrl") or _cf_fallback_cdn_url(fid, fname)
        sha1 = ""
        for h in item.get("hashes") or []:
            if h.get("algo") == 1:
                sha1 = str(h.get("value") or "")
                break
        subdir = "resourcepacks" if fname.lower().endswith(".zip") and "resource" in str(item.get("displayName", "")).lower() else "mods"
        external_files.append(
            {
                "path": f"{subdir}/{fname}",
                "url": dl_url,
                "fallback_urls": [_cf_fallback_cdn_url(fid, fname)],
                "sha1": sha1,
                "sha512": "",
                "size": int(item.get("fileLength") or 0),
            }
        )
    return external_files


async def parse_curseforge_zip_bytes(raw_zip: bytes, api_key: str) -> dict[str, Any]:
    try:
        zf = zipfile.ZipFile(io.BytesIO(raw_zip))
    except zipfile.BadZipFile:
        raise HTTPException(status_code=400, detail="Некорректный ZIP-архив CurseForge")

    with zf:
        if "manifest.json" not in zf.namelist():
            raise HTTPException(status_code=400, detail="В архиве CurseForge отсутствует manifest.json")
        manifest = json.loads(zf.read("manifest.json").decode("utf-8"))
        mc_info = manifest.get("minecraft") or {}
        mc_version = str(mc_info.get("version") or "").strip()
        if not mc_version:
            raise HTTPException(status_code=400, detail="В manifest.json не указана версия Minecraft")
        loader, loader_version = _cf_loader_from_manifest(mc_info.get("modLoaders") or [])

        overrides_prefix = str(manifest.get("overrides") or "overrides").strip().strip("/")
        if overrides_prefix:
            overrides_prefix += "/"

        overrides: dict[str, bytes] = {}
        for info in zf.infolist():
            if info.is_dir():
                continue
            norm = info.filename.replace("\\", "/").lstrip("/")
            if overrides_prefix and not norm.startswith(overrides_prefix):
                continue
            rel = _safe_rel_posix(norm[len(overrides_prefix) :])
            if rel:
                overrides[rel.as_posix()] = zf.read(info)

    external_files = await resolve_curseforge_manifest(manifest, api_key)
    return {
        "name": str(manifest.get("name") or "CurseForge Pack"),
        "mc_version": mc_version,
        "loader": loader,
        "loader_version": loader_version,
        "external_files": external_files,
        "overrides": overrides,
    }
