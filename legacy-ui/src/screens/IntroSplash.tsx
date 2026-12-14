/**
 * IntroSplash — стартовая анимация при запуске лаунчера.
 * Пиксельная звезда падает по диагонали, разворачивается и вспыхивает,
 * затем экран гаснет и управление передаётся следующему экрану.
 */
export function IntroSplash(): React.ReactElement {
  return (
    <div className="intro-splash" aria-hidden="true">
      <div className="intro-star">✦</div>
      <div className="intro-wordmark">STELLARIA</div>
      <div className="intro-sub">Запуск лаунчера…</div>
    </div>
  );
}