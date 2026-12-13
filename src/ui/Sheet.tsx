import { useRef, useSyncExternalStore, type ReactNode } from "react";
import { X } from "lucide-react";
import { IconButton } from "./Button";
import { useFocusTrap } from "./useFocusTrap";

const WIDE = "(min-width: 1366px)";
function subscribe(cb: () => void) {
  if (typeof window.matchMedia !== "function") return () => {};
  const m = window.matchMedia(WIDE);
  m.addEventListener("change", cb);
  return () => m.removeEventListener("change", cb);
}
export function useIsWide(): boolean {
  return useSyncExternalStore(
    subscribe,
    () => (typeof window.matchMedia === "function" ? window.matchMedia(WIDE).matches : false),
    () => false
  );
}

/**
 * Detail panel. ≥1366px: in-flow 360px column beside the data (non-modal).
 * Below: overlay drawer with focus trap, Esc to close, focus restored to trigger.
 */
export function DetailPanel({
  open,
  title,
  subtitle,
  onClose,
  footer,
  children,
}: {
  open: boolean;
  title: string;
  subtitle?: string;
  onClose: () => void;
  footer?: ReactNode;
  children: ReactNode;
}) {
  const wide = useIsWide();
  const ref = useRef<HTMLElement | null>(null);
  const modal = !wide;

  useFocusTrap(ref, open, modal, onClose);

  if (!open) return null;

  const body = (
    <aside
      ref={ref}
      role={modal ? "dialog" : "complementary"}
      aria-modal={modal || undefined}
      aria-label={title}
      className={
        modal
          ? "anim-sheet fixed inset-y-0 right-0 z-50 flex w-full max-w-sm flex-col border-l border-line-strong bg-overlay backdrop-blur-xl shadow-overlay"
          : "anim-sheet sticky top-0 flex max-h-[calc(100vh-15rem)] min-h-80 w-[360px] shrink-0 flex-col self-start rounded-md glass"
      }
    >
      <div className="flex items-start justify-between gap-3 border-b border-line px-4 py-3">
        <div className="min-w-0">
          <h3 className="text-sm font-semibold text-text">{title}</h3>
          {subtitle && <p className="num mt-0.5 break-all text-xs text-text-2">{subtitle}</p>}
        </div>
        <IconButton label={`Close ${title}`} onClick={onClose} data-autofocus className="-mr-2 -mt-1">
          <X className="h-4 w-4" />
        </IconButton>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto px-4 py-4">{children}</div>
      {footer && <div className="border-t border-line px-4 py-3">{footer}</div>}
    </aside>
  );

  return modal ? (
    <>
      <div className="fixed inset-0 z-40 bg-canvas/70" onClick={onClose} aria-hidden />
      {body}
    </>
  ) : (
    body
  );
}
