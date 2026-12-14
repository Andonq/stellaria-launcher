import { IconX } from "../components/Icons";
import { fmtShortDate } from "../lib/api";
import { useLauncherStore } from "../state/useLauncherStore";

export function NewsModal(): React.ReactElement | null {
  const item = useLauncherStore((s) => s.newsModalItem);
  const closeNewsModal = useLauncherStore((s) => s.closeNewsModal);

  if (!item) return null;

  return (
    <div
      id="news-modal"
      className="modal-backdrop"
      onClick={(e) => {
        if (e.target === e.currentTarget) closeNewsModal();
      }}
    >
      <div className="modal-card narrow">
        <div className="modal-head">
          <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
              <span id="news-modal-tag" className="news-tag is-update">
                {item.tag || "ОБНОВЛЕНИЕ"}
              </span>
              <span id="news-modal-date" className="news-date">
                {fmtShortDate(item.created_at) || "Сегодня"}
              </span>
            </div>
            <h3 id="news-modal-title" className="modal-title">
              {item.title}
            </h3>
          </div>
          <button
            id="close-news-modal"
            type="button"
            className="btn-icon btn-sm"
            aria-label="Закрыть"
            onClick={closeNewsModal}
          >
            <IconX size={14} />
          </button>
        </div>
        <div id="news-modal-body" className="news-modal-body">
          {item.body || "Без дополнительного текста."}
        </div>
      </div>
    </div>
  );
}
