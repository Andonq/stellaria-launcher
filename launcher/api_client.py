from __future__ import annotations

from pathlib import Path
from typing import Any, Callable

import httpx


class ApiError(RuntimeError):
    def __init__(self, message: str, status_code: int = 400):
        super().__init__(message)
        self.status_code = status_code


class StellariaApiClient:
    def __init__(self, base_url: str, token: str = ""):
        self.base_url = base_url.rstrip("/")
        self.token = token

    def _headers(self) -> dict[str, str]:
        if self.token:
            return {"Authorization": f"Bearer {self.token}"}
        return {}

    async def _request(self, method: str, path: str, **kwargs: Any) -> Any:
        url = f"{self.base_url}{path}"
        headers = {**self._headers(), **kwargs.pop("headers", {})}
        timeout = kwargs.pop("timeout", 30.0)
        try:
            async with httpx.AsyncClient(timeout=timeout) as client:
                resp = await client.request(method, url, headers=headers, **kwargs)
        except httpx.RequestError as exc:
            raise ApiError(
                f"Не удалось подключиться к серверу Stellaria ({self.base_url}). Проверьте, запущен ли сервер.",
                status_code=502,
            ) from exc
        if resp.status_code >= 400:
            detail = f"HTTP {resp.status_code}"
            try:
                body = resp.json()
                detail = body.get("detail") or body.get("errorMessage") or detail
            except Exception:
                if resp.text:
                    detail = resp.text[:200]
            raise ApiError(detail, status_code=resp.status_code)
        if not resp.content:
            return {}
        return resp.json()

    async def health(self) -> dict[str, Any]:
        return await self._request("GET", "/api/health", timeout=6.0)

    async def login(self, username: str, password: str) -> dict[str, Any]:
        return await self._request(
            "POST",
            "/api/auth/login",
            json={"username": username, "password": password},
        )

    async def register(self, username: str, password: str, invite_code: str = "") -> dict[str, Any]:
        return await self._request(
            "POST",
            "/api/auth/register",
            json={"username": username, "password": password, "invite_code": invite_code},
        )

    async def get_me(self) -> dict[str, Any]:
        return await self._request("GET", "/api/auth/me")

    async def upload_skin(self, file_bytes: bytes, filename: str, model: str = "classic") -> dict[str, Any]:
        return await self._request(
            "POST",
            "/api/skins/upload",
            data={"model": model},
            files={"file": (filename, file_bytes, "image/png")},
        )

    async def delete_skin(self) -> dict[str, Any]:
        return await self._request("DELETE", "/api/skins")

    async def upload_cape(self, file_bytes: bytes, filename: str) -> dict[str, Any]:
        return await self._request(
            "POST",
            "/api/capes/upload",
            files={"file": (filename, file_bytes, "image/png")},
        )

    async def delete_cape(self) -> dict[str, Any]:
        return await self._request("DELETE", "/api/capes")

    async def list_modpacks(self) -> list[dict[str, Any]]:
        data = await self._request("GET", "/api/modpacks")
        return data.get("modpacks", [])

    async def get_manifest(self, pack_id: str) -> dict[str, Any]:
        return await self._request("GET", f"/api/modpacks/{pack_id}/manifest")

    async def download_modpack_file(
        self,
        pack_id: str,
        rel_path: str,
        dest_path: Path,
        on_chunk: Callable[[int], None] | None = None,
    ) -> None:
        url = f"{self.base_url}/api/modpacks/{pack_id}/files/{rel_path}"
        dest_path.parent.mkdir(parents=True, exist_ok=True)
        tmp_path = dest_path.with_suffix(dest_path.suffix + ".part")
        try:
            async with httpx.AsyncClient(timeout=120.0) as client:
                async with client.stream("GET", url, headers=self._headers()) as resp:
                    if resp.status_code >= 400:
                        raise ApiError(f"Ошибка скачивания {rel_path}: HTTP {resp.status_code}", resp.status_code)
                    with tmp_path.open("wb") as f:
                        async for chunk in resp.aiter_bytes(chunk_size=65536):
                            f.write(chunk)
                            if on_chunk:
                                on_chunk(len(chunk))
        except httpx.RequestError as exc:
            tmp_path.unlink(missing_ok=True)
            raise ApiError(
                f"Не удалось подключиться к серверу Stellaria ({self.base_url}). Проверьте, запущен ли сервер.",
                status_code=502,
            ) from exc
        tmp_path.replace(dest_path)

    async def list_rooms(self) -> list[dict[str, Any]]:
        data = await self._request("GET", "/api/rooms")
        return data.get("rooms", [])

    async def create_room(
        self,
        name: str,
        modpack_id: str = "",
        modpack_name: str = "",
        mc_version: str = "",
        max_players: int = 8,
    ) -> dict[str, Any]:
        return await self._request(
            "POST",
            "/api/rooms",
            json={
                "name": name,
                "modpack_id": modpack_id,
                "modpack_name": modpack_name,
                "mc_version": mc_version,
                "max_players": max_players,
            },
        )

    async def close_room(self, room_id: str) -> dict[str, Any]:
        return await self._request("DELETE", f"/api/rooms/{room_id}")

    async def list_news(self) -> list[dict[str, Any]]:
        data = await self._request("GET", "/api/news", timeout=8.0)
        return data.get("news", [])

