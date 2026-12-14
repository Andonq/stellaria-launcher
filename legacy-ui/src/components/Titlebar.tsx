export function Titlebar(): React.ReactElement {
  return (
    <header className="millida-titlebar">
      <div className="tb-center">
        <span className="brand-badge-sm" aria-hidden="true">
          <img
            src="/static/assets/favicon.png"
            alt=""
            width={16}
            height={16}
            style={{ imageRendering: "pixelated" }}
          />
        </span>
        <span className="tb-name">STELLARIA LAUNCHER</span>
      </div>
    </header>
  );
}
