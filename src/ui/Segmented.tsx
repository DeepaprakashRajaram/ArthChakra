import { useRef, type KeyboardEvent, type ReactNode } from "react";
import { cx } from "./cx";

export interface SegmentOption<T extends string> {
  value: T;
  label: string;
  icon?: ReactNode;
  count?: number;
}

interface Props<T extends string> {
  label: string;
  value: T;
  options: SegmentOption<T>[];
  onChange: (v: T) => void;
  /** "tabs" switches panels (tablist); "filter" is a single-choice radiogroup. */
  role?: "tabs" | "filter";
  idPrefix?: string;
}

export function Segmented<T extends string>({ label, value, options, onChange, role = "filter", idPrefix }: Props<T>) {
  const refs = useRef<Array<HTMLButtonElement | null>>([]);
  const isTabs = role === "tabs";

  const onKey = (e: KeyboardEvent, idx: number) => {
    if (e.key !== "ArrowRight" && e.key !== "ArrowLeft" && e.key !== "Home" && e.key !== "End") return;
    e.preventDefault();
    const n = options.length;
    const next = e.key === "Home" ? 0 : e.key === "End" ? n - 1 : (idx + (e.key === "ArrowRight" ? 1 : -1) + n) % n;
    onChange(options[next].value);
    refs.current[next]?.focus();
  };

  return (
    <div
      role={isTabs ? "tablist" : "radiogroup"}
      aria-label={label}
      className="inline-flex rounded-sm border border-line-strong bg-sunken p-0.5"
    >
      {options.map((o, i) => {
        const active = o.value === value;
        return (
          <button
            key={o.value}
            ref={(el) => {
              refs.current[i] = el;
            }}
            type="button"
            role={isTabs ? "tab" : "radio"}
            id={idPrefix ? `${idPrefix}-${o.value}` : undefined}
            aria-selected={isTabs ? active : undefined}
            aria-checked={isTabs ? undefined : active}
            tabIndex={active ? 0 : -1}
            onClick={() => onChange(o.value)}
            onKeyDown={(e) => onKey(e, i)}
            className={cx(
              "inline-flex h-6 items-center gap-1.5 rounded-xs px-2.5 text-xs font-medium transition-colors duration-150",
              active ? "bg-raised text-text shadow-[0_0_0_1px_var(--c-line-strong)]" : "text-text-2 hover:text-text"
            )}
          >
            {o.icon}
            {o.label}
            {o.count !== undefined && <span className="num text-text-3">{o.count}</span>}
          </button>
        );
      })}
    </div>
  );
}
