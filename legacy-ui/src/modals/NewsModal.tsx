import { fmtShortDate } from "../lib/api";
import { useLauncherStore } from "../state/useLauncherStore";

export function NewsModal(): React.ReactElement {
  const item = useLauncherStore((s) => s.newsModalItem);
  const closeNewsModal = useLauncherStore((s) => s.closeNewsModal);

  return (
    <div
      id="news-modal"
      className={item ? "modal-backdrop" : "modal-backdrop hidden"}
      onClick={(e) => {
        if (e.target === e.currentTarget) closeNewsModal();
      }}
    >
      <div className="modal-window modal-narrow px-box">
        <div className="modal-header">
          <div>
            <div className="news-modal-meta-line">
              <span id="news-modal-tag" className="news-tag-pill">
                {item ? `${item.pinned ? "📌 " : ""}${item.tag || "ОБНОВЛЕНИЕ"}` : "ОБНОВЛЕНИЕ"}
              </span>
              <span id="news-modal-date" className="meta-text">
                {item ? fmtShortDate(item.created_at) : ""}
              </span>
            </div>
            <h3 id="news-modal-title">{item?.title || "Новость"}</h3>
          </div>
          <button
            id="close-news-modal"
            className="mc-btn mc-btn-dark btn-sm"
            type="button"
            onClick={closeNewsModal}
          >
            ✕
          </button>
        </div>
        <div id="news-modal-body" className="news-modal-body">
          {item ? item.body || "Без дополнительного текста." : ""}
        </div>
      </div>
    </div>
  );
}
