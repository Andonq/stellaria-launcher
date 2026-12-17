import { useEffect, useState } from "react";
import {
  IconFolder,
  IconPlay,
  IconPlus,
  IconRefresh,
  IconSearch,
  IconTrash,
} from "../components/Icons";
import { fmtBytes } from "../lib/api";
import { spotlightMouseMove } from "../lib/motion";
import { useSlideIndicator } from "../lib/useSlideIndicator";
import { getSelectedPackFromState, useLauncherStore } from "../state/useLauncherStore";
import type { ModpackSummary } from "../types/api";
import { ModsScreen } from "./ModsScreen";

type PackFilter = "all" | "installed" | "neoforge" | "fabric" | "tech" | "rpg";

interface DisplayPack extends ModpackSummary {
  category: "tech" | "rpg" | "other";
  accent: string;
}

const FALLBACK_PACKS: DisplayPack[] = [
  {
    id: "create-aero",
    slug: "all-of-create-aeronautics",
    name: "All of Create Aeronautics",
    mc_version: "1.21.1",
    loader: "NeoForge",
    lan_mod: "e4mc",
    revision: 4,
    file_count: 148,
    total_size: 482_000_000,
    installed: true,
    needs_update: false,
    category: "tech",
    accent: "#3f3226",
  },
  {
    id: "better-adv",
    slug: "better-adventures",
    name: "Better Adventures",
    mc_version: "1.21.4",
    loader: "Fabric",
    lan_mod: "e4mc",
    revision: 2,
    file_count: 112,
    total_size: 318_000_000,
    installed: true,
    needs_update: false,
    category: "rpg",
    accent: "#23362c",
  },
  {
    id: "technomagic",
    slug: "technomagic-core",
    name: "TechnoMagic Core",
    mc_version: "1.20.1",
    loader: "Forge",
    lan_mod: "e4mc",
    revision: 6,
    file_count: 184,
    total_size: 620_000_000,
    installed: false,
    needs_update: false,
    category: "tech",
    accent: "#2c283d",
  },
  {
    id: "medieval-stellaria",
    slug: "medieval-stellaria",
    name: "Medieval Stellaria",
    mc_version: "1.20.1",
    loader: "Fabric",
    lan_mod: "e4mc",
    revision: 3,
    file_count: 134,
    total_size: 410_000_000,
    installed: false,
    needs_update: false,
    category: "rpg",
    accent: "#382c26",
  },
  {
    id: "skyblock-horizon",
    slug: "skyblock-horizon",
    name: "SkyBlock Horizon",
    mc_version: "1.21.1",
    loader: "NeoForge",
    lan_mod: "e4mc",
    revision: 1,
    file_count: 96,
    total_size: 270_000_000,
    installed: false,
    needs_update: false,
    category: "other",
    accent: "#232e3c",
  },
  {
    id: "vanilla-sodium",
    slug: "vanilla-plus-sodium",
    name: "Vanilla+ Sodium",
    mc_version: "1.21.4",
    loader: "Fabric",
    lan_mod: "e4mc",
    revision: 5,
    file_count: 42,
    total_size: 94_000_000,
    installed: false,
    needs_update: false,
    category: "other",
    accent: "#243429",
  },
];

function PackCoverArtwork({ title, accent }: { title: string; accent: string }): React.ReactElement {
  return (
    <svg viewBox="0 0 320 120" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
      <defs>
        <linearGradient id={`pc-${title.length}`} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stopColor="#141418" />
          <stop offset="100%" stopColor={accent} />
        </linearGradient>
      </defs>
      <rect width="320" height="120" fill={`url(#pc-${title.length})`} />
      <rect x="28" y="78" width="264" height="42" fill="rgba(9,9,11,0.35)" />
      <rect x="44" y="62" width="42" height="24" fill="rgba(255,255,255,0.06)" />
      <rect x="196" y="46" width="68" height="36" fill="rgba(255,255,255,0.05)" />
      <rect x="220" y="34" width="24" height="12" fill="rgba(255,255,255,0.07)" />
    </svg>
  );
}

export function ModpacksScreen(): React.ReactElement | null {
  const activeView = useLauncherStore((s) => s.activeView);
  const modpacksMode = useLauncherStore((s) => s.modpacksMode);
  const backendReachable = useLauncherStore((s) => s.backendReachable);
  const snapshot = useLauncherStore((s) => s.snapshot);
  const modpacks = useLauncherStore((s) => s.modpacks);
  const selectedPackId = useLauncherStore((s) => s.selectedPackId);

  const loadModpacks = useLauncherStore((s) => s.loadModpacks);
  const selectPack = useLauncherStore((s) => s.selectPack);
  const playPack = useLauncherStore((s) => s.playPack);
  const syncPack = useLauncherStore((s) => s.syncPack);
  const closeAllViews = useLauncherStore((s) => s.closeAllViews);
  const openPackFolder = useLauncherStore((s) => s.openPackFolder);
  const uninstallPack = useLauncherStore((s) => s.uninstallPack);
  const openDataDir = useLauncherStore((s) => s.openDataDir);
  const showToast = useLauncherStore((s) => s.showToast);

  const [filter, setFilter] = useState<PackFilter>("all");
  const [search, setSearch] = useState("");

  // Плашка активного фильтра плавно переезжает между пунктами.
  const { containerRef: filterBarRef, indicatorStyle: filterPillStyle } =
    useSlideIndicator(filter);
  // Подтверждение удаления в два клика: иконка корзины → «Удалить?».
  const [confirmDeleteSlug, setConfirmDeleteSlug] = useState<string | null>(null);
  // Сборка сейчас удаляется — на карточке показываем «Удаляем…».
  const [deletingSlug, setDeletingSlug] = useState<string | null>(null);

  useEffect(() => {
    if (!confirmDeleteSlug) return;
    const timer = window.setTimeout(() => setConfirmDeleteSlug(null), 4000);
    return () => window.clearTimeout(timer);
  }, [confirmDeleteSlug]);

  if (activeView !== "modpacks") {
    return null;
  }

  if (modpacksMode === "mods") {
    return <ModsScreen />;
  }

  const baseUrl = (snapshot?.server_url || "").replace(/\/$/, "");
  const activePack = getSelectedPackFromState({ modpacks, selectedPackId });

  const sourcePacks: DisplayPack[] = modpacks.length
    ? modpacks.map((p) => ({
        ...p,
        category:
          /create|tech|indus/i.test(p.name)
            ? "tech"
            : /rpg|advent|mediev/i.test(p.name)
              ? "rpg"
              : "other",
        accent: "#27272e",
      }))
    : FALLBACK_PACKS;

  const q = search.trim().toLowerCase();
  const filteredPacks = sourcePacks.filter((p) => {
    if (filter === "installed" && !p.installed) return false;
    if (filter === "neoforge" && !p.loader.toLowerCase().includes("neoforge")) return false;
    if (filter === "fabric" && !p.loader.toLowerCase().includes("fabric")) return false;
    if (filter === "tech" && p.category !== "tech") return false;
    if (filter === "rpg" && p.category !== "rpg") return false;
    if (q && !p.name.toLowerCase().includes(q) && !p.mc_version.toLowerCase().includes(q)) {
      return false;
    }
    return true;
  });

  // Действие основной кнопки карточки:
  // • сборка установлена — «Играть»;
  // • доступно обновление — «Обновить»;
  // • сборка не установлена — «Выбрать»: только выбираем её и
  //   возвращаемся на главный экран, где установка выполняется уже там.
  const handleCardAction = (pack: DisplayPack) => {
    if (!backendReachable) {
      selectPack(pack.id);
      showToast(`Выбрана сборка «${pack.name}»`);
      return;
    }
    if (pack.installed && !pack.needs_update) {
      void playPack(pack.id);
    } else if (pack.needs_update) {
      void syncPack(pack.id);
    } else {
      selectPack(pack.id);
      showToast(
        `Выбрана сборка «${pack.name}» — установите её на главном экране`
      );
      closeAllViews();
    }
  };

  return (
    <section id="view-modpacks" className="page-wrap">
      <header className="page-header">
        <div className="page-header-left">
          <h1 className="page-title">Сборки</h1>

          <div
            className="filter-bar"
            role="tablist"
            aria-label="Фильтр сборок"
            ref={filterBarRef}
          >
            <span
              className="tab-slide-pill"
              aria-hidden="true"
              style={filterPillStyle}
            />
            {(
              [
                ["all", "Все"],
                ["installed", "Установленные"],
                ["neoforge", "NeoForge"],
                ["fabric", "Fabric"],
                ["tech", "Техно"],
                ["rpg", "RPG"],
              ] as Array<[PackFilter, string]>
            ).map(([key, label]) => (
              <button
                key={key}
                type="button"
                role="tab"
                aria-selected={filter === key}
                data-active={filter === key}
                className={`filter-tab ${filter === key ? "active" : ""}`}
                onClick={() => setFilter(key)}
              >
                {label}
              </button>
            ))}
          </div>
        </div>

        <div className="page-header-right">
          <div className="search-box" style={{ width: 205 }}>
            <IconSearch size={14} />
            <input
              id="packs-search-input"
              type="text"
              className="field-input"
              placeholder="Поиск сборок..."
              value={search}
              onChange={(e) => setSearch(e.target.value)}
            />
          </div>

          {backendReachable ? (
            <button
              id="refresh-packs-btn"
              type="button"
              className="btn-icon btn-sm"
              title="Обновить список сборок"
              onClick={() => void loadModpacks()}
            >
              <IconRefresh size={14} />
            </button>
          ) : null}

          <button
            id="create-custom-pack-btn"
            type="button"
            className="btn-secondary btn-sm"
            onClick={() => {
              if (backendReachable) {
                void openDataDir();
              } else {
                showToast("Собственные сборки добавляются в папку instances/");
              }
            }}
          >
            <IconPlus size={14} />
            <span>Своя сборка</span>
          </button>
        </div>
      </header>

      <div id="modpacks-grid" className="packs-grid">
        {!filteredPacks.length ? (
          <div style={{ color: "#71717A", fontSize: 13 }}>
            Сборки по выбранному фильтру не найдены.
          </div>
        ) : (
          filteredPacks.map((p, idx) => {
            const imgSrc = p.icon_url
              ? `${baseUrl}${p.icon_url}?t=${encodeURIComponent(p.updated_at || String(p.revision))}`
              : null;
            const isSelected = activePack?.id === p.id;
            return (
              <article
                key={p.id}
                className={`pack-card spotlight stagger-rise ${isSelected ? "selected" : ""}`}
                onMouseMove={spotlightMouseMove}
                style={
                  idx < 12
                    ? ({ "--stagger-i": idx } as React.CSSProperties)
                    : undefined
                }
                onClick={() => {
                  if (isSelected) {
                    // Повторный клик по выбранной сборке — снять выбор.
                    selectPack("");
                    showToast(`Сборка «${p.name}» снята`);
                  } else {
                    selectPack(p.id);
                  }
                }}
              >
                <div className="pack-cover">
                  {imgSrc ? (
                    <img src={imgSrc} alt={p.name} />
                  ) : (
                    <PackCoverArtwork title={p.name} accent={p.accent} />
                  )}
                  {p.installed ? (
                    <span className="pack-installed-tag">
                      <span className="status-dot" />
                      <span>Установлена</span>
                    </span>
                  ) : null}
                </div>

                <div className="pack-card-body">
                  <div className="pack-card-name">{p.name}</div>

                  <div className="pack-card-foot">
                    <span className="pack-card-meta">
                      {p.mc_version} · {p.loader}
                    </span>

                    <div
                      className="pack-card-actions"
                      onClick={(e) => e.stopPropagation()}
                    >
                      {p.installed && backendReachable ? (
                        <button
                          type="button"
                          className="btn-icon btn-sm"
                          title="Папка сборки"
                          aria-label={`Папка ${p.name}`}
                          onClick={() => void openPackFolder(p.slug)}
                        >
                          <IconFolder size={13} />
                        </button>
                      ) : null}

                      {p.installed && backendReachable ? (
                        deletingSlug === p.slug ? (
                          <button
                            type="button"
                            className="btn-secondary btn-sm btn-danger-ghost"
                            disabled
                            title="Идёт удаление сборки"
                          >
                            <IconTrash size={13} />
                            <span>Удаляем…</span>
                          </button>
                        ) : confirmDeleteSlug === p.slug ? (
                          <button
                            type="button"
                            className="btn-secondary btn-sm btn-danger-ghost"
                            title="Нажмите ещё раз, чтобы удалить сборку"
                            onClick={() => {
                              setConfirmDeleteSlug(null);
                              setDeletingSlug(p.slug);
                              void uninstallPack(p.slug, p.name).finally(() =>
                                setDeletingSlug(null)
                              );
                            }}
                          >
                            <IconTrash size={13} />
                            <span>Удалить?</span>
                          </button>
                        ) : (
                          <button
                            type="button"
                            className="btn-icon btn-sm"
                            title="Удалить сборку (нужно два клика)"
                            aria-label={`Удалить ${p.name}`}
                            onClick={() => setConfirmDeleteSlug(p.slug)}
                          >
                            <IconTrash size={13} />
                          </button>
                        )
                      ) : null}

                      <button
                        type="button"
                        className={
                          p.installed && !p.needs_update
                            ? "btn-primary btn-sm"
                            : "btn-secondary btn-sm"
                        }
                        title={p.total_size ? fmtBytes(p.total_size) : undefined}
                        onClick={() => handleCardAction(p)}
                      >
                        {p.installed && !p.needs_update ? (
                          <>
                            <IconPlay size={11} />
                            <span>Играть</span>
                          </>
                        ) : p.needs_update ? (
                          <span>Обновить</span>
                        ) : (
                          <span>Выбрать</span>
                        )}
                      </button>
                    </div>
                  </div>
                </div>
              </article>
            );
          })
        )}
      </div>
    </section>
  );
}
