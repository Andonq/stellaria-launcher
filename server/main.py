from __future__ import annotations

from contextlib import asynccontextmanager
from pathlib import Path
from typing import Any

from fastapi import FastAPI
from fastapi.middleware.cors import CORSMiddleware
from fastapi.responses import FileResponse, RedirectResponse
from fastapi.staticfiles import StaticFiles

from .auth_api import router as auth_router
from .config import ensure_dirs
from .database import get_setting, init_db, load_or_create_rsa_keys
from .modpacks import router as modpacks_router
from .relay import router as relay_router
from .yggdrasil import router as yggdrasil_router

ADMIN_UI_DIR = Path(__file__).resolve().parent / "admin_ui"


@asynccontextmanager
async def lifespan(_: FastAPI):
    ensure_dirs()
    init_db()
    load_or_create_rsa_keys()
    yield


app = FastAPI(title="Stellaria Server", version="1.0.0", lifespan=lifespan)

app.add_middleware(
    CORSMiddleware,
    allow_origins=["*"],
    allow_credentials=True,
    allow_methods=["*"],
    allow_headers=["*"],
)

app.include_router(yggdrasil_router)
app.include_router(auth_router)
app.include_router(modpacks_router)
app.include_router(relay_router)


@app.get("/api/health")
async def health() -> dict[str, Any]:
    return {
        "status": "ok",
        "server_name": get_setting("server_name", "Stellaria"),
        "require_invite": get_setting("require_invite", "1") == "1",
    }


@app.get("/")
async def root_redirect() -> RedirectResponse:
    return RedirectResponse(url="/admin")


@app.get("/admin")
@app.get("/admin/")
async def admin_index() -> FileResponse:
    return FileResponse(ADMIN_UI_DIR / "index.html")


if ADMIN_UI_DIR.exists():
    app.mount("/admin/static", StaticFiles(directory=str(ADMIN_UI_DIR)), name="admin_static")
