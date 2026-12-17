import { useMemo, useRef, useState, type ChangeEvent } from "react";
import { IconFolder, IconPlus, IconSearch, IconX } from "../components/Icons";
import { FileDropOverlay } from "../components/FileDropOverlay";
import { fmtBytes } from "../lib/api";
import { useSlideIndicator } from "../lib/useSlideIndicator";
import { getSelectedPackFromState, useLauncherStore } from "../state/useLauncherStore";

type ModsTab = "catalog" | "installed" | "updates";
type StateFilter = "all" | "on" | "off";

const JAR_EXTS = [".jar"];

interface ModItem {
  id: string;
  code: string;
  name: string;
  summary: string;
  version: string;
  sizeLabel: string;
  installed: boolean;
  enabled: boolean;
  hasUpdate: boolean;
  newVersion?: string;
}

const DEFAULT_MODS: ModItem[] = [
  {
    id: "sodium",
    code: "SO",
    name: "Sodium",
    summary: "Оптимизация рендеринга и кадров",
    version: "v0.6.2",
    sizeLabel: "1.4 МБ",
    installed: true,
    enabled: true,
    hasUpdate: true,
    newVersion: "v0.6.5",
  },
  {
    id: "iris",
    code: "IR",
    name: "Iris Shaders",
    summary: "Поддержка шейдеров для Sodium",
    version: "v1.8.1",
    sizeLabel: "2.3 МБ",
    installed: true,
    enabled: true,
    hasUpdate: false,
  },
  {
    id: "create",
    code: "CR",
    name: "Create",
    summary: "Механизмы, конвейеры и кинетика",
    version: "v6.0.2",
    sizeLabel: "14.8 МБ",
    installed: true,
    enabled: true,
    hasUpdate: true,
    newVersion: "v6.0.4",
  },
  {
    id: "aeronautics",
    code: "CA",
    name: "Create: Aeronautics",
    summary: "Физические дирижабли и транспорт",
    version: "v1.2.0",
    sizeLabel: "8.6 МБ",
    installed: true,
    enabled: true,
    hasUpdate: false,
  },
  {
    id: "jei",
    code: "JE",
    name: "Just Enough Items",
    summary: "Справочник рецептов и предметов",
    version: "v19.21.0",
    sizeLabel: "1.9 МБ",
    installed: true,
    enabled: true,
    hasUpdate: true,
    newVersion: "v19.22.1",
  },
  {
    id: "xaero",
    code: "XM",
    name: "Xaero's Minimap",
    summary: "Миникарта и путевые точки",
    version: "v24.6.1",
    sizeLabel: "2.1 МБ",
    installed: true,
    enabled: false,
    hasUpdate: false,
  },
  {
    id: "ferrite",
    code: "FC",
    name: "FerriteCore",
    summary: "Снижение потребления оперативной памяти",
    version: "v7.0.2",
    sizeLabel: "0.2 МБ",
    installed: false,
    enabled: false,
    hasUpdate: false,
  },
  {
    id: "entityculling",
    code: "EC",
    name: "Entity Culling",
    summary: "Отсечение невидимых сущностей",
    version: "v1.7.2",
    sizeLabel: "0.3 МБ",
    installed: false,
    enabled: false,
    hasUpdate: false,
  },
];

export function ModsScreen(): React.ReactElement {
  const backendReachable = useLauncherStore((s) => s.backendReachable);
  const modpacks = useLauncherStore((s) => s.modpacks);
  const selectedPackId = useLauncherStore((s) => s.selectedPackId);
  const inspectedDetails = useLauncherStore((s) => s.inspectedDetails);
  const openPackFolder = useLauncherStore((s) => s.openPackFolder);
  const openDataDir = useLauncherStore((s) => s.openDataDir);
  const showToast = useLauncherStore((s) => s.showToast);

  const [subTab, setSubTab] = useState<ModsTab>("catalog");

  // Белая линия активной вкладки плавно скользит между табами.
  const { containerRef: subtabsRef, indicatorStyle: subtabLineStyle } =
    useSlideIndicator(subTab);
  const [search, setSearch] = useState("");
  const [stateFilter, setStateFilter] = useState<StateFilter>("all");
  const [modsState, setModsState] = useState<ModItem[]>(DEFAULT_MODS);
  const jarInputRef = useRef<HTMLInputElement | null>(null);

  const pack = getSelectedPackFromState({ modpacks, selectedPackId });

  const resolvedMods = useMemo<ModItem[]>(() => {
    if (inspectedDetails && inspectedDetails.mods.length > 0) {
      return inspectedDetails.mods.map((m, idx) => {
        const raw = (m.name || m.path.split(/[\\/]/).pop() || `mod-${idx}`).replace(/\.jar$/i, "");
        const letters = raw
          .replace(/[^a-zA-Z0-9]/g, "")
          .slice(0, 2)
          .toUpperCase() || "MD";
        return {
          id: m.path,
          code: letters,
          name: raw,
          summary: m.path,
          version: m.source === "cdn" ? "CDN" : "Сборка",
          sizeLabel: fmtBytes(m.size),
          installed: true,
          enabled: true,
          hasUpdate: false,
        };
      });
    }
    return modsState;
  }, [inspectedDetails, modsState]);

  const installedCount = resolvedMods.filter((m) => m.installed).length;
  const updatesCount = resolvedMods.filter((m) => m.hasUpdate).length;

  const q = search.trim().toLowerCase();
  const visibleMods = resolvedMods.filter((m) => {
    if (subTab === "installed" && !m.installed) return false;
    if (subTab === "updates" && !m.hasUpdate) return false;
    if (stateFilter === "on" && !m.enabled) return false;
    if (stateFilter === "off" && m.enabled) return false;
    if (!q) return true;
    return (
      m.name.toLowerCase().includes(q) ||
      m.summary.toLowerCase().includes(q)
    );
  });

  const toggleMod = (id: string) => {
    const mod = resolvedMods.find((m) => m.id === id);
    setModsState((prev) =>
      prev.map((m) =>
        m.id === id
          ? { ...m, installed: true, enabled: !m.enabled }
          : m
      )
    );
    if (mod) {
      showToast(
        mod.enabled
          ? `Мод «${mod.name}» выключен`
          : `Мод «${mod.name}» включён`,
        "success"
      );
    }
  };

  const updateMod = (id: string) => {
    setModsState((prev) =>
      prev.map((m) =>
        m.id === id
          ? {
              ...m,
              version: m.newVersion || m.version,
              hasUpdate: false,
            }
          : m
      )
    );
    showToast("Мод обновлён");
  };

  const handleOpenFolder = () => {
    if (!backendReachable) {
      showToast("Папка с модами доступна при запущенном клиенте");
      return;
    }
    if (pack) {
      void openPackFolder(pack.slug);
    } else {
      void openDataDir();
    }
  };

  const addJarFiles = (files: File[]) => {
    if (!files.length) return;
    setModsState((prev) => {
      let next = prev;
      files.forEach((file, i) => {
        const cleanName = file.name.replace(/\.jar$/i, "");
        const code = cleanName.replace(/[^a-zA-Z0-9]/g, "").slice(0, 2).toUpperCase() || "JR";
        next = [
          {
            id: `custom-${Date.now()}-${i}`,
            code,
            name: cleanName,
            summary: "Пользовательский .jar файл",
            version: "Локально",
            sizeLabel: fmtBytes(file.size),
            installed: true,
            enabled: true,
            hasUpdate: false,
          },
          ...next,
        ];
      });
      return next;
    });
    setSubTab("installed");
    showToast(
      files.length === 1
        ? `Добавлен ${files[0].name}`
        : `Добавлено модов: ${files.length}`,
      "success"
    );
  };

  const handleAddJar = (e: ChangeEvent<HTMLInputElement>) => {
    const files = Array.from(e.target.files || []);
    e.target.value = "";
    addJarFiles(files);
  };

  return (
    <section id="view-mods" className="page-wrap">
      <header className="page-header">
        <div className="page-header-left">
          <h1 className="page-title">Моды</h1>
          <span className="mono" style={{ fontSize: 12, color: "#71717A" }}>
            {pack ? `${pack.name} · ${pack.mc_version}` : "Сборка не выбрана"}
          </span>
        </div>

        <div className="page-header-right">
          <div className="mods-state-seg" role="group" aria-label="Состояние модов">
            {(
              [
                ["all", "Все"],
                ["on", "Включённые"],
                ["off", "Выключенные"],
              ] as Array<[StateFilter, string]>
            ).map(([key, label]) => (
              <button
                key={key}
                type="button"
                data-active={stateFilter === key}
                className={`mods-state-chip${stateFilter === key ? " active" : ""}`}
                onClick={() => setStateFilter(key)}
              >
                {label}
              </button>
            ))}
          </div>

          <div className={`search-box${search ? " has-clear" : ""}`} style={{ width: 220 }}>
            <IconSearch size={14} />
            <input
              id="mods-search-input"
              type="text"
              className="field-input"
              placeholder="Поиск модов..."
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Escape" && search) {
                  e.preventDefault();
                  e.stopPropagation();
                  setSearch("");
                }
              }}
            />
            {search ? (
              <button
                type="button"
                className="search-clear-btn"
                aria-label="Очистить поиск"
                title="Очистить (Esc)"
                onClick={() => setSearch("")}
              >
                <IconX size={12} />
              </button>
            ) : null}
          </div>

          <button
            id="mods-open-folder-btn"
            type="button"
            className="btn-secondary btn-sm"
            onClick={handleOpenFolder}
          >
            <IconFolder size={14} />
            <span>Папка с модами</span>
          </button>

          <button
            id="mods-add-jar-btn"
            type="button"
            className="btn-primary btn-sm"
            onClick={() => jarInputRef.current?.click()}
          >
            <IconPlus size={14} />
            <span>.jar</span>
          </button>
          <input
            ref={jarInputRef}
            type="file"
            accept=".jar"
            className="hidden"
            onChange={handleAddJar}
          />
        </div>
      </header>

      <div
        className="subtabs-line"
        role="tablist"
        aria-label="Фильтр модов"
        ref={subtabsRef}
      >
        <span
          className="subtab-slide-line"
          aria-hidden="true"
          style={subtabLineStyle}
        />
        <button
          id="mods-tab-catalog"
          type="button"
          role="tab"
          aria-selected={subTab === "catalog"}
          data-active={subTab === "catalog"}
          className={`subtab-btn ${subTab === "catalog" ? "active" : ""}`}
          onClick={() => setSubTab("catalog")}
        >
          <span>Каталог</span>
          <span className="count-chip">{resolvedMods.length}</span>
        </button>

        <button
          id="mods-tab-installed"
          type="button"
          role="tab"
          aria-selected={subTab === "installed"}
          data-active={subTab === "installed"}
          className={`subtab-btn ${subTab === "installed" ? "active" : ""}`}
          onClick={() => setSubTab("installed")}
        >
          <span>Установленные</span>
          <span className="count-chip">{installedCount}</span>
        </button>

        <button
          id="mods-tab-updates"
          type="button"
          role="tab"
          aria-selected={subTab === "updates"}
          data-active={subTab === "updates"}
          className={`subtab-btn ${subTab === "updates" ? "active" : ""}`}
          onClick={() => setSubTab("updates")}
        >
          <span>Обновления</span>
          <span className="count-chip">{updatesCount}</span>
        </button>
      </div>

      <div
        id="mods-list-container"
        className="mods-list-card stagger-rise"
        style={{ "--stagger-i": 1 } as React.CSSProperties}
      >
        {!visibleMods.length ? (
          <div style={{ padding: 24, color: "#71717A", fontSize: 13 }}>
            Моды по текущему фильтру не найдены.
          </div>
        ) : (
          visibleMods.map((mod, idx) => (
            <div
              key={mod.id}
              className={`mod-list-row${idx < 12 ? " stagger-rise" : ""}`}
              style={idx < 12 ? ({ "--stagger-i": idx } as React.CSSProperties) : undefined}
            >
              <div className="mod-row-left">
                <span className="mod-monogram">{mod.code}</span>
                <div className="mod-row-info">
                  <span className="mod-row-name">{mod.name}</span>
                  <span className="mod-row-desc">{mod.summary}</span>
                </div>
              </div>

              <div className="mod-row-right">
                <span className="mod-row-ver">
                  {mod.version} · {mod.sizeLabel}
                </span>

                {subTab === "updates" && mod.hasUpdate ? (
                  <button
                    type="button"
                    className="btn-primary btn-sm"
                    onClick={() => updateMod(mod.id)}
                  >
                    Обновить до {mod.newVersion}
                  </button>
                ) : (
                  <button
                    type="button"
                    role="switch"
                    aria-checked={mod.enabled}
                    aria-label={`Переключить ${mod.name}`}
                    className={`ui-switch ${mod.enabled ? "on" : ""}`}
                    onClick={() => toggleMod(mod.id)}
                  />
                )}
              </div>
            </div>
          ))
        )}
      </div>

      <FileDropOverlay
        enabled
        extensions={JAR_EXTS}
        label="Отпустите .jar — мод добавится в список"
        hint="Моды появятся во вкладке «Установленные»"
        onFiles={addJarFiles}
      />
    </section>
  );
}
