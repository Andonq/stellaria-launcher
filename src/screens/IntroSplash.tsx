import { IconSparkle } from "../components/Icons";

export function IntroSplash(): React.ReactElement {
  return (
    <div className="intro-splash" aria-hidden="true">
      <div className="intro-star">
        <IconSparkle size={26} />
      </div>
      <div className="intro-wordmark">STELLARIA</div>
      <div className="intro-sub">v1.2.1</div>
    </div>
  );
}
