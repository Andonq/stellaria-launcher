import { useLauncherStore } from "../state/useLauncherStore";

export function Toast(): React.ReactElement {
  const toastMessage = useLauncherStore((s) => s.toastMessage);

  return (
    <div
      id="toast"
      className={toastMessage ? "toast px-box-sm" : "toast px-box-sm hidden"}
    >
      {toastMessage ?? ""}
    </div>
  );
}
