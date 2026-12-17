import { AnimatePresence, motion } from "framer-motion";
import { useLauncherStore } from "../state/useLauncherStore";

/**
 * Стек тостов внизу справа: новые мягко въезжают снизу, старые уезжают.
 * Каждому тосту ~2.8 секунды жизни (таймер в сторе); максимум четыре.
 */
export function Toast(): React.ReactElement {
  const toasts = useLauncherStore((s) => s.toasts);

  return (
    <div className="toast-stack" role="status" aria-live="polite">
      <AnimatePresence initial={false}>
        {toasts.map((t) => (
          <motion.div
            key={t.id}
            layout
            className={`toast-pill tone-${t.tone}`}
            initial={{ opacity: 0, y: 16, scale: 0.96 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 10, scale: 0.96 }}
            transition={{ duration: 0.24, ease: [0.22, 1, 0.36, 1] }}
          >
            {t.msg}
          </motion.div>
        ))}
      </AnimatePresence>
    </div>
  );
}
