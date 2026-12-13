from __future__ import annotations

import os
import re
import shutil
import zipfile
from pathlib import Path
from typing import Callable

import httpx

from .config import get_runtimes_dir


def required_java_version(mc_version: str) -> int:
    """Return required Java major version (8, 17, or 21) for a Minecraft version."""
    m = re.search(r"1\.(\d+)(?:\.(\d+))?", mc_version.strip())
    if not m:
        return 21
    minor = int(m.group(1))
    patch = int(m.group(2) or 0)
    if minor <= 16:
        return 8
    if minor < 20 or (minor == 20 and patch < 5):
        return 17
    return 21


def _find_java_binary(runtime_root: Path) -> Path | None:
    exe_name = "javaw.exe" if os.name == "nt" else "java"
    direct = runtime_root / "bin" / exe_name
    if direct.exists():
        return direct
    for candidate in runtime_root.rglob(exe_name):
        if candidate.parent.name == "bin":
            return candidate
    return None


async def ensure_java(
    mc_version: str,
    java_override: str = "",
    progress_cb: Callable[[str, int], None] | None = None,
) -> Path:
    if java_override:
        p = Path(java_override)
        if p.exists():
            return p

    java_ver = required_java_version(mc_version)
    runtime_dir = get_runtimes_dir() / f"java-{java_ver}"
    existing = _find_java_binary(runtime_dir)
    if existing:
        return existing

    if progress_cb:
        progress_cb(f"Скачивание Java {java_ver} (Adoptium Temurin)...", 0)

    os_name = "windows" if os.name == "nt" else "linux"
    url = (
        f"https://api.adoptium.net/v3/binary/latest/{java_ver}/ga/"
        f"{os_name}/x64/jre/hotspot/normal/eclipse"
    )
    archive_path = get_runtimes_dir() / f"java-{java_ver}.zip"

    async with httpx.AsyncClient(follow_redirects=True, timeout=300.0) as client:
        async with client.stream("GET", url) as resp:
            resp.raise_for_status()
            total = int(resp.headers.get("content-length") or 0)
            downloaded = 0
            with archive_path.open("wb") as f:
                async for chunk in resp.aiter_bytes(chunk_size=131072):
                    f.write(chunk)
                    downloaded += len(chunk)
                    if progress_cb and total > 0:
                        pct = int(downloaded * 90 / total)
                        progress_cb(f"Скачивание Java {java_ver} ({pct}%)...", pct)

    if progress_cb:
        progress_cb(f"Распаковка Java {java_ver}...", 92)

    extract_tmp = get_runtimes_dir() / f"java-{java_ver}-tmp"
    if extract_tmp.exists():
        shutil.rmtree(extract_tmp, ignore_errors=True)
    extract_tmp.mkdir(parents=True, exist_ok=True)

    with zipfile.ZipFile(archive_path, "r") as zf:
        zf.extractall(extract_tmp)

    archive_path.unlink(missing_ok=True)

    # Flatten single top-level directory from Adoptium zip
    children = list(extract_tmp.iterdir())
    if runtime_dir.exists():
        shutil.rmtree(runtime_dir, ignore_errors=True)
    if len(children) == 1 and children[0].is_dir():
        shutil.move(str(children[0]), str(runtime_dir))
        shutil.rmtree(extract_tmp, ignore_errors=True)
    else:
        shutil.move(str(extract_tmp), str(runtime_dir))

    binary = _find_java_binary(runtime_dir)
    if not binary:
        raise RuntimeError(f"Не удалось найти java после распаковки в {runtime_dir}")

    if progress_cb:
        progress_cb(f"Java {java_ver} готова", 100)
    return binary
