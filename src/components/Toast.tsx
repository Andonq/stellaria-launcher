import { useLauncherStore } from "../state/useLauncherStore";

export function Toast(): React.ReactElement | null {
  const toastMessage = useLauncherStore((s) => s.toastMessage);
  if (!toastMessage) return null;

  return (
    <div id="toast" className="toast-pill" role="status">
      {toastMessage}
    </div>
  );
}
