import { useState, type ReactNode } from "react";
import { Check, Copy } from "lucide-react";
import { formatPaiseInr } from "../types/arthchakra";
import { cx } from "./cx";

export function Mono({ children, className, title }: { children: ReactNode; className?: string; title?: string }) {
  return (
    <span className={cx("num", className)} title={title}>
      {children}
    </span>
  );
}

/** Signed rupee amount. Credit = sage with "+", debit = text with "−". Sign always present. */
export function Money({
  paise,
  direction,
  className,
}: {
  paise: number;
  direction?: "CREDIT" | "DEBIT" | string;
  className?: string;
}) {
  const sign = direction === "CREDIT" ? "+" : direction === "DEBIT" ? "−" : "";
  return (
    <span className={cx("num text-right", direction === "CREDIT" ? "text-low" : "text-text", className)}>
      {sign}
      {formatPaiseInr(paise)}
    </span>
  );
}

/** Middle-truncated identifier with the full value in title and an optional copy button. */
export function Hash({ value, head = 6, tail = 6, copy = false }: { value: string; head?: number; tail?: number; copy?: boolean }) {
  const [done, setDone] = useState(false);
  const short = value.length > head + tail + 1 ? `${value.slice(0, head)}…${value.slice(-tail)}` : value;
  return (
    <span className="inline-flex items-center gap-1">
      <span className="num" title={value}>
        {short}
      </span>
      {copy && (
        <button
          type="button"
          aria-label={done ? "Copied" : `Copy ${value}`}
          onClick={async () => {
            try {
              await navigator.clipboard.writeText(value);
              setDone(true);
              setTimeout(() => setDone(false), 1500);
            } catch {
              /* clipboard unavailable */
            }
          }}
          className="inline-flex h-5 w-5 items-center justify-center rounded-xs text-text-3 hover:bg-raised hover:text-text"
        >
          {done ? <Check className="h-3 w-3" /> : <Copy className="h-3 w-3" />}
        </button>
      )}
    </span>
  );
}

export function Kbd({ children }: { children: ReactNode }) {
  return (
    <kbd className="num rounded-xs border border-line-strong bg-sunken px-1 py-px text-xs text-text-2">{children}</kbd>
  );
}
