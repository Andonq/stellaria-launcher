from __future__ import annotations

import asyncio
import hashlib
import json
import os
import re
import shlex
import shutil
import subprocess
from pathlib import Path, PurePosixPath
from typing import Any, Callable

import httpx
import minecraft_launcher_lib

from .api_client import StellariaApiClient
from .config import get_cache_dir, get_instances_dir, get_tools_dir
from .java_manager import ensure_java

LAN_PORT_REGEXES = [
    re.compile(r"Local game hosted on port (\d+)", re.IGNORECASE),
    re.compile(r"Локальная игра запущена на порту (\d+)", re.IGNORECASE),
    re.compile(r"started on port (\d+)", re.IGNORECASE),
]

PROTECTED_PLAYER_ROOTS = {"saves", "options.txt", "servers.dat", "screenshots", "logs"}


def _sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        while True:
            chunk = f.read(65536)
            if not chunk:
                break
            h.update(chunk)
    return h.hexdigest()


def _sha1_file(path: Path) -> str:
    h = hashlib.sha1()
    with path.open("rb") as f:
        while True:
            chunk = f.read(65536)
            if not chunk:
                break
            h.update(chunk)
    return h.hexdigest()


def _file_matches_entry(path: Path, entry: dict[str, Any]) -> bool:
    if not path.exists() or not path.is_file():
        return False
    if entry.get("sha256"):
        return _sha256_file(path) == entry["sha256"]
    if entry.get("sha1"):
        return _sha1_file(path) == entry["sha1"]
    expected_size = int(entry.get("size") or 0)
    return expected_size > 0 and path.stat().st_size == expected_size


def _safe_instance_path(instance_dir: Path, rel_path: str) -> Path:
    norm = rel_path.replace("\\", "/").strip().lstrip("/")
    pure = PurePosixPath(norm)
    if not norm or pure.is_absolute() or ".." in pure.parts:
        raise ValueError(f"Unsafe manifest path: {rel_path}")
    base = instance_dir.resolve()
    target = (base / Path(*pure.parts)).resolve()
    target.relative_to(base)
    return target


async def ensure_authlib_injector(
    progress_cb: Callable[[str, int], None] | None = None,
) -> Path:
    jar_path = get_tools_dir() / "authlib-injector.jar"
    if jar_path.exists() and jar_path.stat().st_size > 10000:
        return jar_path

    if progress_cb:
        progress_cb("Загрузка authlib-injector для системы скинов...", 5)

    api_url = "https://api.github.com/repos/yushijinhun/authlib-injector/releases/latest"
    async with httpx.AsyncClient(follow_redirects=True, timeout=60.0) as client:
        resp = await client.get(api_url, headers={"Accept": "application/vnd.github+json"})
        resp.raise_for_status()
        release = resp.json()
        assets = release.get("assets", [])
        jar_asset = next(
            (a for a in assets if str(a.get("name", "")).endswith(".jar") and "javadoc" not in a["name"] and "sources" not in a["name"]),
            None,
        )
        if not jar_asset:
            raise RuntimeError("Не найден .jar в релизе authlib-injector")

        dl_url = jar_asset["browser_download_url"]
        tmp_path = jar_path.with_suffix(".jar.part")
        async with client.stream("GET", dl_url) as dl:
            dl.raise_for_status()
            with tmp_path.open("wb") as f:
                async for chunk in dl.aiter_bytes(chunk_size=65536):
                    f.write(chunk)
        tmp_path.replace(jar_path)

    if progress_cb:
        progress_cb("authlib-injector готов", 10)
    return jar_path


async def _download_external_entry(
    client: httpx.AsyncClient,
    entry: dict[str, Any],
    dest: Path,
    on_chunk: Callable[[int], None] | None = None,
) -> None:
    urls = [entry["url"], *(entry.get("fallback_urls") or [])]
    dest.parent.mkdir(parents=True, exist_ok=True)
    tmp_path = dest.with_suffix(dest.suffix + ".part")
    last_exc: Exception | None = None
    for url in urls:
        if not url:
            continue
        try:
            async with client.stream("GET", url, headers={"User-Agent": "StellariaLauncher/1.0"}) as resp:
                resp.raise_for_status()
                with tmp_path.open("wb") as f:
                    async for chunk in resp.aiter_bytes(chunk_size=65536):
                        f.write(chunk)
                        if on_chunk:
                            on_chunk(len(chunk))
            tmp_path.replace(dest)
            return
        except Exception as exc:
            last_exc = exc
            tmp_path.unlink(missing_ok=True)
    raise RuntimeError(f"Не удалось скачать {entry['path']}: {last_exc}")


async def sync_modpack(
    api: StellariaApiClient,
    pack_id: str,
    progress_cb: Callable[[str, int], None] | None = None,
) -> dict[str, Any]:
    if progress_cb:
        progress_cb("Получение списка файлов сборки...", 12)

    manifest = await api.get_manifest(pack_id)
    pack = manifest["modpack"]
    files = manifest.get("files", [])
    ext_files = manifest.get("external_files", [])

    instance_dir = get_instances_dir() / pack["slug"]
    instance_dir.mkdir(parents=True, exist_ok=True)

    managed_marker = instance_dir / ".stellaria_managed.json"
    previous_paths: set[str] = set()
    if managed_marker.exists():
        try:
            prev_data = json.loads(managed_marker.read_text(encoding="utf-8"))
            previous_paths = set(prev_data.get("paths", []))
        except Exception:
            previous_paths = set()

    new_paths = {entry["path"] for entry in files} | {entry["path"] for entry in ext_files}

    # Remove previously managed files no longer present in manifest (never touch player saves/options)
    for old_rel in previous_paths - new_paths:
        top_part = old_rel.split("/", 1)[0]
        if top_part in PROTECTED_PLAYER_ROOTS:
            continue
        try:
            old_file = _safe_instance_path(instance_dir, old_rel)
            if old_file.exists() and old_file.is_file():
                old_file.unlink()
        except Exception:
            pass

    server_todo = [
        entry for entry in files
        if not _file_matches_entry(_safe_instance_path(instance_dir, entry["path"]), entry)
    ]
    ext_todo = [
        entry for entry in ext_files
        if not _file_matches_entry(_safe_instance_path(instance_dir, entry["path"]), entry)
    ]

    total_count = len(server_todo) + len(ext_todo)
    total_bytes = (
        sum(int(e.get("size", 0)) for e in server_todo)
        + sum(int(e.get("size", 0)) for e in ext_todo)
    ) or 1
    done_bytes = 0
    done_count = 0

    def _on_chunk(n: int) -> None:
        nonlocal done_bytes
        done_bytes += n

    for entry in server_todo:
        done_count += 1
        dest = _safe_instance_path(instance_dir, entry["path"])
        if progress_cb:
            pct = 15 + int(done_bytes * 40 / total_bytes)
            progress_cb(f"Скачивание ({done_count}/{total_count}): {entry['path']}", pct)
        await api.download_modpack_file(pack_id, entry["path"], dest, on_chunk=_on_chunk)

    if ext_todo:
        sem = asyncio.Semaphore(6)
        async with httpx.AsyncClient(follow_redirects=True, timeout=120.0) as client:
            async def _worker(entry: dict[str, Any]) -> None:
                nonlocal done_count
                async with sem:
                    done_count += 1
                    dest = _safe_instance_path(instance_dir, entry["path"])
                    if progress_cb:
                        pct = min(54, 15 + int(done_bytes * 40 / total_bytes))
                        progress_cb(f"CDN ({done_count}/{total_count}): {entry['path']}", pct)
                    await _download_external_entry(client, entry, dest, on_chunk=_on_chunk)

            await asyncio.gather(*(_worker(e) for e in ext_todo))

    managed_marker.write_text(
        json.dumps(
            {
                "pack_id": pack_id,
                "revision": pack.get("revision", 1),
                "paths": sorted(new_paths),
            },
            indent=2,
            ensure_ascii=False,
        ),
        encoding="utf-8",
    )

    if progress_cb:
        progress_cb(f"Файлы сборки «{pack['name']}» синхронизированы", 55)

    return {
        "modpack": pack,
        "instance_dir": instance_dir,
        "downloaded_count": total_count,
        "total_files": len(new_paths),
    }


async def ensure_lan_mod(
    instance_dir: Path,
    mc_version: str,
    loader: str,
    lan_mod: str,
    progress_cb: Callable[[str, int], None] | None = None,
) -> Path | None:
    mods_dir = instance_dir / "mods"
    mods_dir.mkdir(parents=True, exist_ok=True)

    # Clean up stale stellaria-lan-*.jar files
    target_filename = f"stellaria-lan-{lan_mod}.jar"
    for existing in mods_dir.glob("stellaria-lan-*.jar"):
        if lan_mod == "none" or existing.name != target_filename:
            existing.unlink(missing_ok=True)

    if lan_mod not in ("e4mc", "world-host") or loader not in ("fabric", "forge", "neoforge", "quilt"):
        return None

    dest_jar = mods_dir / target_filename
    if dest_jar.exists():
        return dest_jar

    cache_dir = get_cache_dir() / "lan_mods"
    cache_dir.mkdir(parents=True, exist_ok=True)
    cached_jar = cache_dir / f"{lan_mod}-{mc_version}-{loader}.jar"
    if cached_jar.exists() and cached_jar.stat().st_size > 1000:
        shutil.copy2(cached_jar, dest_jar)
        return dest_jar

    if progress_cb:
        progress_cb(f"Подбор встроенного LAN-мода ({lan_mod}) для {mc_version}...", 58)

    try:
        url = f"https://api.modrinth.com/v2/project/{lan_mod}/version"
        params = {
            "loaders": json.dumps([loader]),
            "game_versions": json.dumps([mc_version]),
        }
        async with httpx.AsyncClient(timeout=20.0, follow_redirects=True) as client:
            resp = await client.get(url, params=params, headers={"User-Agent": "StellariaLauncher/1.0"})
            if resp.status_code != 200:
                return None
            versions = resp.json()
            if not versions:
                return None
            files = versions[0].get("files", [])
            primary = next((f for f in files if f.get("primary")), files[0] if files else None)
            if not primary or not primary.get("url"):
                return None

            tmp_cache = cached_jar.with_suffix(".jar.part")
            async with client.stream("GET", primary["url"]) as dl:
                dl.raise_for_status()
                with tmp_cache.open("wb") as out:
                    async for chunk in dl.aiter_bytes(chunk_size=65536):
                        out.write(chunk)
            tmp_cache.replace(cached_jar)
            shutil.copy2(cached_jar, dest_jar)
            return dest_jar
    except Exception:
        # Layer 1 Stellaria LAN tunnel always remains available as fallback
        return None


def _is_mc_120_or_newer(mc_version: str) -> bool:
    m = re.search(r"1\.(\d+)", mc_version)
    if not m:
        return True
    return int(m.group(1)) >= 20


def _install_sync(
    instance_dir: Path,
    mc_version: str,
    loader: str,
    loader_version: str,
    java_path: Path,
    status_cb: Callable[[str], None],
) -> str:
    callback = {
        "setStatus": lambda text: status_cb(str(text)),
        "setProgress": lambda value: None,
        "setMax": lambda value: None,
    }
    inst_str = str(instance_dir)
    if loader == "vanilla":
        minecraft_launcher_lib.install.install_minecraft_version(
            mc_version, inst_str, callback=callback
        )
        return mc_version

    ml = minecraft_launcher_lib.mod_loader.get_mod_loader(loader)
    version_id = ml.install(
        mc_version,
        inst_str,
        loader_version=loader_version or None,
        callback=callback,
        java=str(java_path),
    )
    return version_id


async def install_minecraft_and_loader(
    instance_dir: Path,
    mc_version: str,
    loader: str,
    loader_version: str,
    java_path: Path,
    progress_cb: Callable[[str, int], None] | None = None,
) -> str:
    if progress_cb:
        progress_cb(f"Установка/проверка Minecraft {mc_version} ({loader})...", 65)

    loop = asyncio.get_running_loop()

    def _thread_status(msg: str) -> None:
        if progress_cb:
            loop.call_soon_threadsafe(progress_cb, msg, 75)

    version_id = await asyncio.to_thread(
        _install_sync,
        instance_dir,
        mc_version,
        loader,
        loader_version,
        java_path,
        _thread_status,
    )
    if progress_cb:
        progress_cb(f"Minecraft {mc_version} готов ({version_id})", 92)
    return version_id


def build_launch_command(
    *,
    version_id: str,
    instance_dir: Path,
    mc_version: str,
    java_path: Path,
    authlib_jar: Path,
    server_url: str,
    username: str,
    user_uuid: str,
    access_token: str,
    ram_mb: int,
    extra_jvm_args: str = "",
    quick_join_address: str = "",
) -> list[str]:
    jvm_args = [
        f"-Xmx{max(1024, int(ram_mb))}M",
        "-Xms512M",
        f"-javaagent:{authlib_jar}={server_url.rstrip('/')}/api/yggdrasil",
        "-Dauthlibinjector.side=client",
    ]
    if extra_jvm_args.strip():
        jvm_args.extend(shlex.split(extra_jvm_args.strip()))

    options: dict[str, Any] = {
        "username": username,
        "uuid": user_uuid.replace("-", "").lower(),
        "token": access_token,
        "executablePath": str(java_path),
        "jvmArguments": jvm_args,
        "launcherName": "Stellaria",
        "launcherVersion": "1.0.0",
    }

    cmd = minecraft_launcher_lib.command.get_minecraft_command(
        version_id, str(instance_dir), options
    )

    if quick_join_address:
        if _is_mc_120_or_newer(mc_version):
            cmd.extend(["--quickPlayMultiplayer", quick_join_address])
        else:
            host, _, port = quick_join_address.partition(":")
            cmd.extend(["--server", host])
            if port:
                cmd.extend(["--port", port])
    return cmd


def parse_lan_port_from_line(line: str) -> int | None:
    for rx in LAN_PORT_REGEXES:
        m = rx.search(line)
        if m:
            try:
                port = int(m.group(1))
                if 1 <= port <= 65535:
                    return port
            except ValueError:
                pass
    return None


async def launch_modpack(
    *,
    api: StellariaApiClient,
    pack_id: str,
    server_url: str,
    username: str,
    user_uuid: str,
    access_token: str,
    ram_mb: int,
    extra_jvm_args: str = "",
    java_override: str = "",
    quick_join_address: str = "",
    progress_cb: Callable[[str, int], None] | None = None,
    log_cb: Callable[[str], None] | None = None,
    lan_port_cb: Callable[[int], None] | None = None,
    on_exit_cb: Callable[[int], None] | None = None,
) -> tuple[subprocess.Popen[str], dict[str, Any]]:
    manifest_info = await sync_modpack(api, pack_id, progress_cb=progress_cb)
    pack = manifest_info["modpack"]
    instance_dir: Path = manifest_info["instance_dir"]
    mc_version = pack["mc_version"]
    loader = pack["loader"]
    loader_version = pack.get("loader_version", "")
    lan_mod = pack.get("lan_mod", "e4mc")

    java_path = await ensure_java(
        mc_version, java_override=java_override, progress_cb=progress_cb
    )
    authlib_jar = await ensure_authlib_injector(progress_cb=progress_cb)
    await ensure_lan_mod(instance_dir, mc_version, loader, lan_mod, progress_cb=progress_cb)
    version_id = await install_minecraft_and_loader(
        instance_dir, mc_version, loader, loader_version, java_path, progress_cb=progress_cb
    )

    if progress_cb:
        progress_cb(f"Запуск Minecraft ({pack['name']})...", 98)

    effective_ram = ram_mb or int(pack.get("recommended_ram_mb") or 4096)
    cmd = build_launch_command(
        version_id=version_id,
        instance_dir=instance_dir,
        mc_version=mc_version,
        java_path=java_path,
        authlib_jar=authlib_jar,
        server_url=server_url,
        username=username,
        user_uuid=user_uuid,
        access_token=access_token,
        ram_mb=effective_ram,
        extra_jvm_args=extra_jvm_args,
        quick_join_address=quick_join_address,
    )

    creationflags = subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0
    proc = subprocess.Popen(
        cmd,
        cwd=str(instance_dir),
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
        creationflags=creationflags,
    )

    if progress_cb:
        progress_cb("Игра запущена!", 100)

    async def _watch_output() -> None:
        assert proc.stdout is not None
        while True:
            line = await asyncio.to_thread(proc.stdout.readline)
            if not line:
                break
            clean = line.rstrip("\r\n")
            if log_cb:
                log_cb(clean)
            detected_port = parse_lan_port_from_line(clean)
            if detected_port and lan_port_cb:
                lan_port_cb(detected_port)
        code = await asyncio.to_thread(proc.wait)
        if on_exit_cb:
            on_exit_cb(code)

    asyncio.create_task(_watch_output())
    return proc, pack
