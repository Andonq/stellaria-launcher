from __future__ import annotations

import hashlib
import io
import json
import os
import re
import shutil
import uuid
import zipfile
from pathlib import Path, PurePosixPath
from typing import Any

from fastapi import APIRouter, Depends, File, Form, HTTPException, Query, UploadFile
from fastapi.responses import FileResponse
from pydantic import BaseModel

from .auth_api import get_current_admin, get_current_user
from .config import get_modpacks_dir
from .database import get_conn, get_curseforge_api_key, utc_now_iso
from .external_packs import (
    download_and_save_icon,
    download_bytes,
    lookup_curseforge_pack,
    lookup_modrinth_pack,
    parse_curseforge_zip_bytes,
    parse_mrpack_bytes,
    save_validated_icon_bytes,
)

router = APIRouter()

SLUG_RE = re.compile(r"^[a-z0-9][a-z0-9_-]{1,48}$")
ALLOWED_LOADERS = {"vanilla", "fabric", "forge", "neoforge", "quilt"}
ALLOWED_LAN_MODS = {"e4mc", "world-host", "none"}
MC_ROOT_MARKERS = {
    "mods",
    "config",
    "resourcepacks",
    "shaderpacks",
    "scripts",
    "kubejs",
    "datapacks",
    "defaultconfigs",
    "options.txt",
    "servers.dat",
}


def _pack_dir(pack_id: str) -> Path:
    base = get_modpacks_dir().resolve()
    target = (base / pack_id).resolve()
    if target.parent != base:
        raise HTTPException(status_code=400, detail="Некорректный ID сборки")
    return target


def _pack_files_dir(pack_id: str) -> Path:
    d = _pack_dir(pack_id) / "files"
    d.mkdir(parents=True, exist_ok=True)
    return d


def _safe_rel_path(raw_path: str) -> PurePosixPath:
    norm = raw_path.replace("\\", "/").strip().lstrip("/")
    if not norm:
        raise HTTPException(status_code=400, detail="Пустой путь файла")
    pure = PurePosixPath(norm)
    if pure.is_absolute() or ".." in pure.parts or any(p in ("", ".") for p in pure.parts):
        raise HTTPException(status_code=400, detail="Недопустимый путь файла")
    return pure


def _resolve_inside(base_dir: Path, rel: PurePosixPath) -> Path:
    base_resolved = base_dir.resolve()
    target = (base_resolved / Path(*rel.parts)).resolve()
    try:
        target.relative_to(base_resolved)
    except ValueError:
        raise HTTPException(status_code=400, detail="Выход за пределы директории сборки запрещён")
    return target


def _sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        while True:
            chunk = f.read(65536)
            if not chunk:
                break
            h.update(chunk)
    return h.hexdigest()


def _external_files_path(pack_id: str) -> Path:
    return _pack_dir(pack_id) / "external_files.json"


def load_external_files(pack_id: str) -> list[dict[str, Any]]:
    p = _external_files_path(pack_id)
    if not p.exists():
        return []
    try:
        data = json.loads(p.read_text(encoding="utf-8"))
        return data if isinstance(data, list) else []
    except Exception:
        return []


def save_external_files(pack_id: str, entries: list[dict[str, Any]]) -> None:
    pdir = _pack_dir(pack_id)
    pdir.mkdir(parents=True, exist_ok=True)
    _external_files_path(pack_id).write_text(
        json.dumps(entries, indent=2, ensure_ascii=False),
        encoding="utf-8",
    )


def compute_pack_manifest(pack_id: str) -> tuple[list[dict[str, Any]], list[dict[str, Any]], int, list[str]]:
    files_dir = _pack_files_dir(pack_id)
    entries: list[dict[str, Any]] = []
    total_size = 0
    top_folders: set[str] = set()

    for root, _, filenames in os.walk(files_dir):
        root_path = Path(root)
        for fname in filenames:
            full = root_path / fname
            rel = full.relative_to(files_dir).as_posix()
            size = full.stat().st_size
            total_size += size
            if "/" in rel:
                top_folders.add(rel.split("/", 1)[0])
            entries.append(
                {
                    "path": rel,
                    "sha256": _sha256_file(full),
                    "size": size,
                }
            )

    entries.sort(key=lambda x: x["path"])
    server_paths = {e["path"] for e in entries}

    ext_filtered: list[dict[str, Any]] = []
    for ext in load_external_files(pack_id):
        rel = str(ext.get("path") or "")
        if not rel or rel in server_paths:
            continue
        ext_filtered.append(ext)
        total_size += int(ext.get("size") or 0)
        if "/" in rel:
            top_folders.add(rel.split("/", 1)[0])
    ext_filtered.sort(key=lambda x: x["path"])
    return entries, ext_filtered, total_size, sorted(top_folders)


def _serialize_pack(row: Any, include_stats: bool = True) -> dict[str, Any]:
    d = {
        "id": row["id"],
        "slug": row["slug"],
        "name": row["name"],
        "description": row["description"],
        "mc_version": row["mc_version"],
        "loader": row["loader"],
        "loader_version": row["loader_version"],
        "lan_mod": row["lan_mod"],
        "recommended_ram_mb": row["recommended_ram_mb"],
        "revision": row["revision"],
        "is_published": bool(row["is_published"]),
        "icon_url": f"/api/modpacks/{row['id']}/icon" if row["icon_filename"] else None,
        "source_type": row["source_type"] if "source_type" in row.keys() else "custom",
        "source_id": row["source_id"] if "source_id" in row.keys() else "",
        "source_version_id": row["source_version_id"] if "source_version_id" in row.keys() else "",
        "source_url": row["source_url"] if "source_url" in row.keys() else "",
        "created_at": row["created_at"],
        "updated_at": row["updated_at"],
    }
    if include_stats:
        entries, ext_entries, total_size, top_folders = compute_pack_manifest(row["id"])
        d["file_count"] = len(entries) + len(ext_entries)
        d["server_file_count"] = len(entries)
        d["external_file_count"] = len(ext_entries)
        d["total_size"] = total_size
        d["managed_folders"] = top_folders
    return d


def _manifest_payload(row: Any) -> dict[str, Any]:
    files, ext_files, total_size, top_folders = compute_pack_manifest(row["id"])
    pack_data = _serialize_pack(row, include_stats=False)
    pack_data["file_count"] = len(files) + len(ext_files)
    pack_data["server_file_count"] = len(files)
    pack_data["external_file_count"] = len(ext_files)
    pack_data["total_size"] = total_size
    pack_data["managed_folders"] = top_folders
    return {
        "modpack": pack_data,
        "files": files,
        "external_files": ext_files,
    }


def _get_pack_or_404(pack_id: str, published_only: bool = False) -> Any:
    with get_conn() as conn:
        row = conn.execute("SELECT * FROM modpacks WHERE id = ?", (pack_id,)).fetchone()
    if not row:
        raise HTTPException(status_code=404, detail="Сборка не найдена")
    if published_only and not row["is_published"]:
        raise HTTPException(status_code=404, detail="Сборка не найдена")
    return row


def _bump_revision(pack_id: str) -> Any:
    with get_conn() as conn:
        conn.execute(
            "UPDATE modpacks SET revision = revision + 1, updated_at = ? WHERE id = ?",
            (utc_now_iso(), pack_id),
        )
        return conn.execute("SELECT * FROM modpacks WHERE id = ?", (pack_id,)).fetchone()


# ---------------- Public / Player Endpoints ----------------

@router.get("/api/modpacks")
async def list_modpacks(_: dict[str, Any] = Depends(get_current_user)) -> dict[str, Any]:
    with get_conn() as conn:
        rows = conn.execute(
            "SELECT * FROM modpacks WHERE is_published = 1 ORDER BY updated_at DESC"
        ).fetchall()
    return {"modpacks": [_serialize_pack(r, include_stats=True) for r in rows]}


@router.get("/api/modpacks/{pack_id}/manifest")
async def get_modpack_manifest(
    pack_id: str,
    _: dict[str, Any] = Depends(get_current_user),
) -> dict[str, Any]:
    row = _get_pack_or_404(pack_id, published_only=True)
    return _manifest_payload(row)


@router.get("/api/modpacks/{pack_id}/files/{file_path:path}")
async def download_modpack_file(
    pack_id: str,
    file_path: str,
    _: dict[str, Any] = Depends(get_current_user),
) -> FileResponse:
    _get_pack_or_404(pack_id, published_only=True)
    rel = _safe_rel_path(file_path)
    full = _resolve_inside(_pack_files_dir(pack_id), rel)
    if not full.exists() or not full.is_file():
        raise HTTPException(status_code=404, detail="Файл не найден")
    return FileResponse(full, filename=full.name)


@router.get("/api/modpacks/{pack_id}/icon")
async def get_modpack_icon(pack_id: str) -> FileResponse:
    row = _get_pack_or_404(pack_id, published_only=False)
    if not row["icon_filename"]:
        raise HTTPException(status_code=404, detail="Иконка не задана")
    icon_path = (_pack_dir(pack_id) / row["icon_filename"]).resolve()
    if not icon_path.exists() or icon_path.parent != _pack_dir(pack_id).resolve():
        raise HTTPException(status_code=404, detail="Иконка не найдена")
    return FileResponse(icon_path)


# ---------------- Admin Endpoints ----------------

class ModpackCreateBody(BaseModel):
    slug: str
    name: str
    description: str = ""
    mc_version: str
    loader: str = "vanilla"
    loader_version: str = ""
    lan_mod: str = "e4mc"
    recommended_ram_mb: int = 4096
    is_published: bool = True


class ModpackUpdateBody(BaseModel):
    name: str | None = None
    description: str | None = None
    mc_version: str | None = None
    loader: str | None = None
    loader_version: str | None = None
    lan_mod: str | None = None
    recommended_ram_mb: int | None = None
    is_published: bool | None = None


@router.get("/api/admin/modpacks")
async def admin_list_modpacks(_: dict[str, Any] = Depends(get_current_admin)) -> dict[str, Any]:
    with get_conn() as conn:
        rows = conn.execute("SELECT * FROM modpacks ORDER BY updated_at DESC").fetchall()
    return {"modpacks": [_serialize_pack(r, include_stats=True) for r in rows]}


@router.post("/api/admin/modpacks")
async def admin_create_modpack(
    body: ModpackCreateBody,
    _: dict[str, Any] = Depends(get_current_admin),
) -> dict[str, Any]:
    slug = body.slug.strip().lower()
    if not SLUG_RE.match(slug):
        raise HTTPException(
            status_code=400,
            detail="Slug должен состоять из латиницы в нижнем регистре, цифр, '-' или '_' (2–49 символов)",
        )
    loader = body.loader.strip().lower()
    if loader not in ALLOWED_LOADERS:
        raise HTTPException(status_code=400, detail=f"Неподдерживаемый загрузчик: {loader}")
    lan_mod = body.lan_mod.strip().lower()
    if lan_mod not in ALLOWED_LAN_MODS:
        raise HTTPException(status_code=400, detail=f"Неподдерживаемый LAN-мод: {lan_mod}")

    pack_id = uuid.uuid4().hex[:12]
    now = utc_now_iso()
    with get_conn() as conn:
        existing = conn.execute("SELECT id FROM modpacks WHERE slug = ?", (slug,)).fetchone()
        if existing:
            raise HTTPException(status_code=409, detail="Сборка с таким slug уже существует")
        conn.execute(
            """
            INSERT INTO modpacks (
                id, slug, name, description, mc_version, loader, loader_version,
                lan_mod, recommended_ram_mb, revision, is_published, created_at, updated_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 1, ?, ?, ?)
            """,
            (
                pack_id,
                slug,
                body.name.strip(),
                body.description.strip(),
                body.mc_version.strip(),
                loader,
                body.loader_version.strip(),
                lan_mod,
                max(1024, min(32768, body.recommended_ram_mb)),
                1 if body.is_published else 0,
                now,
                now,
            ),
        )
        row = conn.execute("SELECT * FROM modpacks WHERE id = ?", (pack_id,)).fetchone()
    _pack_files_dir(pack_id)
    return {"modpack": _serialize_pack(row)}


@router.put("/api/admin/modpacks/{pack_id}")
async def admin_update_modpack(
    pack_id: str,
    body: ModpackUpdateBody,
    _: dict[str, Any] = Depends(get_current_admin),
) -> dict[str, Any]:
    row = _get_pack_or_404(pack_id)
    loader = (body.loader.strip().lower() if body.loader is not None else row["loader"])
    if loader not in ALLOWED_LOADERS:
        raise HTTPException(status_code=400, detail=f"Неподдерживаемый загрузчик: {loader}")
    lan_mod = (body.lan_mod.strip().lower() if body.lan_mod is not None else row["lan_mod"])
    if lan_mod not in ALLOWED_LAN_MODS:
        raise HTTPException(status_code=400, detail=f"Неподдерживаемый LAN-мод: {lan_mod}")

    with get_conn() as conn:
        conn.execute(
            """
            UPDATE modpacks
            SET name = ?, description = ?, mc_version = ?, loader = ?, loader_version = ?,
                lan_mod = ?, recommended_ram_mb = ?, is_published = ?, updated_at = ?
            WHERE id = ?
            """,
            (
                body.name.strip() if body.name is not None else row["name"],
                body.description.strip() if body.description is not None else row["description"],
                body.mc_version.strip() if body.mc_version is not None else row["mc_version"],
                loader,
                body.loader_version.strip() if body.loader_version is not None else row["loader_version"],
                lan_mod,
                max(1024, min(32768, body.recommended_ram_mb))
                if body.recommended_ram_mb is not None
                else row["recommended_ram_mb"],
                (1 if body.is_published else 0) if body.is_published is not None else row["is_published"],
                utc_now_iso(),
                pack_id,
            ),
        )
        updated = conn.execute("SELECT * FROM modpacks WHERE id = ?", (pack_id,)).fetchone()
    return {"modpack": _serialize_pack(updated)}


@router.delete("/api/admin/modpacks/{pack_id}")
async def admin_delete_modpack(
    pack_id: str,
    _: dict[str, Any] = Depends(get_current_admin),
) -> dict[str, Any]:
    _get_pack_or_404(pack_id)
    with get_conn() as conn:
        conn.execute("DELETE FROM modpacks WHERE id = ?", (pack_id,))
    pdir = _pack_dir(pack_id)
    if pdir.exists():
        shutil.rmtree(pdir, ignore_errors=True)
    return {"ok": True}


@router.get("/api/admin/modpacks/{pack_id}/manifest")
async def admin_get_manifest(
    pack_id: str,
    _: dict[str, Any] = Depends(get_current_admin),
) -> dict[str, Any]:
    row = _get_pack_or_404(pack_id)
    return _manifest_payload(row)


@router.post("/api/admin/modpacks/{pack_id}/icon")
async def admin_upload_icon(
    pack_id: str,
    file: UploadFile = File(...),
    _: dict[str, Any] = Depends(get_current_admin),
) -> dict[str, Any]:
    _get_pack_or_404(pack_id)
    raw = await file.read()
    icon_name = save_validated_icon_bytes(raw, _pack_dir(pack_id))
    with get_conn() as conn:
        conn.execute(
            "UPDATE modpacks SET icon_filename = ?, updated_at = ? WHERE id = ?",
            (icon_name, utc_now_iso(), pack_id),
        )
        updated = conn.execute("SELECT * FROM modpacks WHERE id = ?", (pack_id,)).fetchone()
    return {"modpack": _serialize_pack(updated)}


class IconUrlBody(BaseModel):
    url: str


@router.post("/api/admin/modpacks/{pack_id}/icon-url")
async def admin_upload_icon_url(
    pack_id: str,
    body: IconUrlBody,
    _: dict[str, Any] = Depends(get_current_admin),
) -> dict[str, Any]:
    _get_pack_or_404(pack_id)
    raw = await download_bytes(body.url.strip(), timeout=20.0)
    icon_name = save_validated_icon_bytes(raw, _pack_dir(pack_id))
    with get_conn() as conn:
        conn.execute(
            "UPDATE modpacks SET icon_filename = ?, updated_at = ? WHERE id = ?",
            (icon_name, utc_now_iso(), pack_id),
        )
        updated = conn.execute("SELECT * FROM modpacks WHERE id = ?", (pack_id,)).fetchone()
    return {"modpack": _serialize_pack(updated)}


@router.delete("/api/admin/modpacks/{pack_id}/icon")
async def admin_delete_icon(
    pack_id: str,
    _: dict[str, Any] = Depends(get_current_admin),
) -> dict[str, Any]:
    _get_pack_or_404(pack_id)
    for old in _pack_dir(pack_id).glob("icon.*"):
        old.unlink(missing_ok=True)
    with get_conn() as conn:
        conn.execute(
            "UPDATE modpacks SET icon_filename = NULL, updated_at = ? WHERE id = ?",
            (utc_now_iso(), pack_id),
        )
        updated = conn.execute("SELECT * FROM modpacks WHERE id = ?", (pack_id,)).fetchone()
    return {"modpack": _serialize_pack(updated)}


class ExternalLookupBody(BaseModel):
    provider: str
    query: str


@router.post("/api/admin/modpacks/external/lookup")
async def admin_external_lookup(
    body: ExternalLookupBody,
    _: dict[str, Any] = Depends(get_current_admin),
) -> dict[str, Any]:
    provider = body.provider.strip().lower()
    if provider == "modrinth":
        return await lookup_modrinth_pack(body.query)
    if provider == "curseforge":
        return await lookup_curseforge_pack(body.query, get_curseforge_api_key())
    raise HTTPException(status_code=400, detail="Поддерживаются только Modrinth и CurseForge")


class ExternalImportBody(BaseModel):
    provider: str
    project_id: str
    version_id: str
    pack_id: str | None = None
    slug: str | None = None
    name: str | None = None
    description: str | None = None
    lan_mod: str = "e4mc"
    recommended_ram_mb: int = 4096
    is_published: bool = True


@router.post("/api/admin/modpacks/external/import")
async def admin_external_import(
    body: ExternalImportBody,
    _: dict[str, Any] = Depends(get_current_admin),
) -> dict[str, Any]:
    provider = body.provider.strip().lower()
    lan_mod = body.lan_mod.strip().lower()
    if lan_mod not in ALLOWED_LAN_MODS:
        raise HTTPException(status_code=400, detail=f"Неподдерживаемый LAN-мод: {lan_mod}")

    if provider == "modrinth":
        preview = await lookup_modrinth_pack(body.project_id)
    elif provider == "curseforge":
        preview = await lookup_curseforge_pack(body.project_id, get_curseforge_api_key())
    else:
        raise HTTPException(status_code=400, detail="Поддерживаются только Modrinth и CurseForge")

    version_obj = next((v for v in preview["versions"] if v["id"] == body.version_id), None)
    if not version_obj:
        raise HTTPException(status_code=404, detail="Выбранная версия сборки не найдена")

    dl_headers = {"x-api-key": get_curseforge_api_key()} if provider == "curseforge" else None
    raw_archive = await download_bytes(version_obj["download_url"], headers=dl_headers, timeout=180.0)

    if provider == "modrinth":
        parsed = parse_mrpack_bytes(raw_archive)
    else:
        parsed = await parse_curseforge_zip_bytes(raw_archive, get_curseforge_api_key())

    loader = parsed["loader"]
    if loader not in ALLOWED_LOADERS:
        loader = "vanilla"

    now = utc_now_iso()
    existing_row = _get_pack_or_404(body.pack_id) if body.pack_id else None

    if existing_row:
        pack_id = existing_row["id"]
        with get_conn() as conn:
            conn.execute(
                """
                UPDATE modpacks
                SET name = ?, description = ?, mc_version = ?, loader = ?, loader_version = ?,
                    lan_mod = ?, recommended_ram_mb = ?, is_published = ?,
                    source_type = ?, source_id = ?, source_version_id = ?, source_url = ?,
                    revision = revision + 1, updated_at = ?
                WHERE id = ?
                """,
                (
                    (body.name or "").strip() or existing_row["name"],
                    body.description.strip() if body.description is not None else existing_row["description"],
                    parsed["mc_version"],
                    loader,
                    parsed["loader_version"],
                    lan_mod,
                    max(1024, min(32768, body.recommended_ram_mb)),
                    1 if body.is_published else 0,
                    provider,
                    preview["project_id"],
                    body.version_id,
                    preview["source_url"],
                    now,
                    pack_id,
                ),
            )
    else:
        raw_slug = (body.slug or preview["slug"] or "").strip().lower()
        slug = re.sub(r"[^a-z0-9_-]+", "-", raw_slug).strip("-_")[:48]
        if len(slug) < 2:
            slug = f"{provider}-{preview['project_id'][:8].lower()}"
        if not SLUG_RE.match(slug):
            slug = f"pack-{uuid.uuid4().hex[:8]}"

        with get_conn() as conn:
            if conn.execute("SELECT id FROM modpacks WHERE slug = ?", (slug,)).fetchone():
                slug = f"{slug[:40]}-{uuid.uuid4().hex[:6]}"
            pack_id = uuid.uuid4().hex[:12]
            conn.execute(
                """
                INSERT INTO modpacks (
                    id, slug, name, description, mc_version, loader, loader_version,
                    lan_mod, recommended_ram_mb, revision, is_published,
                    source_type, source_id, source_version_id, source_url,
                    created_at, updated_at
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 1, ?, ?, ?, ?, ?, ?, ?)
                """,
                (
                    pack_id,
                    slug,
                    (body.name or "").strip() or preview["name"],
                    (body.description if body.description is not None else preview["description"]).strip(),
                    parsed["mc_version"],
                    loader,
                    parsed["loader_version"],
                    lan_mod,
                    max(1024, min(32768, body.recommended_ram_mb)),
                    1 if body.is_published else 0,
                    provider,
                    preview["project_id"],
                    body.version_id,
                    preview["source_url"],
                    now,
                    now,
                ),
            )

    # Replace files/ with parsed overrides and write external_files.json
    files_dir = _pack_files_dir(pack_id)
    if files_dir.exists():
        shutil.rmtree(files_dir)
        files_dir.mkdir(parents=True, exist_ok=True)
    for rel_str, content in parsed["overrides"].items():
        rel = _safe_rel_path(rel_str)
        dest = _resolve_inside(files_dir, rel)
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(content)

    save_external_files(pack_id, parsed["external_files"])

    # Fetch icon automatically if pack does not have one yet
    row_after = _get_pack_or_404(pack_id)
    if not row_after["icon_filename"] and preview.get("icon_url"):
        icon_name = await download_and_save_icon(preview["icon_url"], _pack_dir(pack_id))
        if icon_name:
            with get_conn() as conn:
                conn.execute(
                    "UPDATE modpacks SET icon_filename = ? WHERE id = ?",
                    (icon_name, pack_id),
                )

    final_row = _get_pack_or_404(pack_id)
    return _manifest_payload(final_row)


def _detect_strip_prefix(names: list[str]) -> str | None:
    cleaned = [n.replace("\\", "/").lstrip("/") for n in names if n and not n.endswith("/")]
    if not cleaned:
        return None
    top_parts = {p.split("/", 1)[0] for p in cleaned if "/" in p}
    has_root_files = any("/" not in p for p in cleaned)
    if has_root_files or len(top_parts) != 1:
        return None
    single_root = next(iter(top_parts))
    if single_root in MC_ROOT_MARKERS:
        return None
    second_parts = {p.split("/", 2)[1] for p in cleaned if p.count("/") >= 1}
    if second_parts & MC_ROOT_MARKERS:
        return single_root + "/"
    return None


@router.post("/api/admin/modpacks/{pack_id}/upload-zip")
async def admin_upload_zip(
    pack_id: str,
    file: UploadFile = File(...),
    replace: bool = Form(False),
    _: dict[str, Any] = Depends(get_current_admin),
) -> dict[str, Any]:
    _get_pack_or_404(pack_id)
    raw = await file.read()
    try:
        zf = zipfile.ZipFile(io.BytesIO(raw))
    except zipfile.BadZipFile:
        raise HTTPException(status_code=400, detail="Некорректный ZIP-архив")

    with zf:
        names = set(zf.namelist())
        if "modrinth.index.json" in names or "manifest.json" in names:
            if "modrinth.index.json" in names:
                parsed = parse_mrpack_bytes(raw)
                source_type = "modrinth"
            else:
                parsed = await parse_curseforge_zip_bytes(raw, get_curseforge_api_key())
                source_type = "curseforge"

            files_dir = _pack_files_dir(pack_id)
            if replace and files_dir.exists():
                shutil.rmtree(files_dir)
                files_dir.mkdir(parents=True, exist_ok=True)
            for rel_str, content in parsed["overrides"].items():
                rel = _safe_rel_path(rel_str)
                dest = _resolve_inside(files_dir, rel)
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(content)
            save_external_files(pack_id, parsed["external_files"])
            loader = parsed["loader"] if parsed["loader"] in ALLOWED_LOADERS else "vanilla"
            with get_conn() as conn:
                conn.execute(
                    """
                    UPDATE modpacks
                    SET mc_version = ?, loader = ?, loader_version = ?, source_type = ?,
                        revision = revision + 1, updated_at = ?
                    WHERE id = ?
                    """,
                    (parsed["mc_version"], loader, parsed["loader_version"], source_type, utc_now_iso(), pack_id),
                )
            return _manifest_payload(_get_pack_or_404(pack_id))

        infos = [info for info in zf.infolist() if not info.is_dir()]
        strip_prefix = _detect_strip_prefix([i.filename for i in infos])
        validated_entries: list[tuple[zipfile.ZipInfo, Path]] = []
        files_dir = _pack_files_dir(pack_id)

        for info in infos:
            entry_name = info.filename.replace("\\", "/").lstrip("/")
            if strip_prefix and entry_name.startswith(strip_prefix):
                entry_name = entry_name[len(strip_prefix):]
            if not entry_name:
                continue
            rel = _safe_rel_path(entry_name)
            dest = _resolve_inside(files_dir, rel)
            validated_entries.append((info, dest))

        if replace and files_dir.exists():
            shutil.rmtree(files_dir)
            files_dir.mkdir(parents=True, exist_ok=True)
            save_external_files(pack_id, [])

        for info, dest in validated_entries:
            dest.parent.mkdir(parents=True, exist_ok=True)
            with zf.open(info, "r") as src, dest.open("wb") as out:
                shutil.copyfileobj(src, out)

    updated = _bump_revision(pack_id)
    return _manifest_payload(updated)


@router.post("/api/admin/modpacks/{pack_id}/files")
async def admin_upload_files(
    pack_id: str,
    subdir: str = Form("mods"),
    files: list[UploadFile] = File(...),
    _: dict[str, Any] = Depends(get_current_admin),
) -> dict[str, Any]:
    _get_pack_or_404(pack_id)
    files_dir = _pack_files_dir(pack_id)
    clean_sub = subdir.replace("\\", "/").strip().strip("/")
    if clean_sub:
        _safe_rel_path(clean_sub)

    for upload in files:
        fname = Path(upload.filename or "").name
        if not fname:
            continue
        rel_str = f"{clean_sub}/{fname}" if clean_sub else fname
        rel = _safe_rel_path(rel_str)
        dest = _resolve_inside(files_dir, rel)
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(await upload.read())

    updated = _bump_revision(pack_id)
    return _manifest_payload(updated)


@router.delete("/api/admin/modpacks/{pack_id}/files")
async def admin_delete_file(
    pack_id: str,
    path: str = Query(...),
    _: dict[str, Any] = Depends(get_current_admin),
) -> dict[str, Any]:
    _get_pack_or_404(pack_id)
    rel = _safe_rel_path(path)
    files_dir = _pack_files_dir(pack_id)
    target = _resolve_inside(files_dir, rel)
    if not target.exists() or not target.is_file():
        raise HTTPException(status_code=404, detail="Файл не найден")
    target.unlink()
    parent = target.parent
    while parent != files_dir.resolve():
        try:
            parent.rmdir()
        except OSError:
            break
        parent = parent.parent

    updated = _bump_revision(pack_id)
    return _manifest_payload(updated)
