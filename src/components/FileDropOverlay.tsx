import { useEffect, useRef, useState } from "react";

interface FileDropOverlayProps {
  /** Показывать оверлей только пока экран активен. */
  enabled: boolean;
  /** Расширения, которые принимаем, например [".jar"]. */
  extensions: string[];
  label: string;
  hint?: string;
  onFiles: (files: File[]) => void;
}

/**
 * Оверлей drag & drop на весь экран: появляется, когда в окно тянут файлы,
 * и принимает только разрешённые расширения — остальное игнорируем,
 * браузерный дефолт не перехватываем.
 */
export function FileDropOverlay({
  enabled,
  extensions,
  label,
  hint,
  onFiles,
}: FileDropOverlayProps): React.ReactElement | null {
  const [active, setActive] = useState(false);
  const depthRef = useRef(0);
  const onFilesRef = useRef(onFiles);
  onFilesRef.current = onFiles;
  const extensionsRef = useRef(extensions);
  extensionsRef.current = extensions;

  useEffect(() => {
    if (!enabled) {
      depthRef.current = 0;
      setActive(false);
      return;
    }
    const hasFiles = (e: DragEvent) =>
      !!e.dataTransfer && Array.from(e.dataTransfer.types || []).includes("Files");

    const onEnter = (e: DragEvent) => {
      if (!hasFiles(e)) return;
      depthRef.current += 1;
      setActive(true);
    };
    const onOver = (e: DragEvent) => {
      if (hasFiles(e)) e.preventDefault();
    };
    const onLeave = (e: DragEvent) => {
      if (!hasFiles(e)) return;
      depthRef.current = Math.max(0, depthRef.current - 1);
      if (depthRef.current === 0) setActive(false);
    };
    const onDrop = (e: DragEvent) => {
      depthRef.current = 0;
      setActive(false);
      if (!hasFiles(e) || !e.dataTransfer) return;
      e.preventDefault();
      const exts = extensionsRef.current;
      const files = Array.from(e.dataTransfer.files).filter((f) =>
        exts.some((ext) => f.name.toLowerCase().endsWith(ext.toLowerCase()))
      );
      if (files.length) onFilesRef.current(files);
    };

    window.addEventListener("dragenter", onEnter);
    window.addEventListener("dragover", onOver);
    window.addEventListener("dragleave", onLeave);
    window.addEventListener("drop", onDrop);
    return () => {
      window.removeEventListener("dragenter", onEnter);
      window.removeEventListener("dragover", onOver);
      window.removeEventListener("dragleave", onLeave);
      window.removeEventListener("drop", onDrop);
    };
  }, [enabled]);

  if (!enabled || !active) return null;

  return (
    <div className="file-drop-overlay" aria-hidden="true">
      <div className="file-drop-zone">
        <div className="file-drop-title">{label}</div>
        {hint ? <div className="file-drop-hint">{hint}</div> : null}
      </div>
    </div>
  );
}