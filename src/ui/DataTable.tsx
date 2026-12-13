import { useRef, type KeyboardEvent, type ReactNode } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { cx } from "./cx";
import { TableSkeleton } from "./Panel";

export interface Column<T> {
  key: string;
  header: string;
  /** CSS grid track, e.g. "1.5fr" or "96px". */
  width: string;
  align?: "left" | "right";
  render: (row: T) => ReactNode;
}

interface Props<T> {
  label: string;
  columns: Column<T>[];
  rows: T[];
  getKey: (row: T) => string;
  selectedKey?: string | null;
  onRowClick?: (row: T, index: number) => void;
  /** Row height in px. */
  rowHeight?: number;
  maxHeight?: number | string;
  /** Rows above this count are windowed. Below it everything renders (cheap, and test-friendly). */
  virtualizeAbove?: number;
  loading?: boolean;
  empty?: ReactNode;
  footer?: ReactNode;
}

export function DataTable<T>({
  label,
  columns,
  rows,
  getKey,
  selectedKey,
  onRowClick,
  rowHeight = 36,
  maxHeight = 520,
  virtualizeAbove = 100,
  loading,
  empty,
  footer,
}: Props<T>) {
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const virtual = rows.length > virtualizeAbove;
  const template = columns.map((c) => c.width).join(" ");

  const v = useVirtualizer({
    count: virtual ? rows.length : 0,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => rowHeight,
    overscan: 12,
  });

  const selectedIndex = rows.findIndex((r) => getKey(r) === selectedKey);

  const move = (to: number) => {
    const i = Math.max(0, Math.min(rows.length - 1, to));
    onRowClick?.(rows[i], i);
    if (virtual) v.scrollToIndex(i);
    else scrollRef.current?.querySelector<HTMLElement>(`[aria-rowindex="${i + 2}"]`)?.scrollIntoView({ block: "nearest" });
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (!onRowClick || rows.length === 0) return;
    if (e.target !== e.currentTarget) return; // let inner buttons/inputs handle their own keys
    if (e.key === "ArrowDown") (e.preventDefault(), move(selectedIndex < 0 ? 0 : selectedIndex + 1));
    else if (e.key === "ArrowUp") (e.preventDefault(), move(selectedIndex < 0 ? 0 : selectedIndex - 1));
    else if (e.key === "Home") (e.preventDefault(), move(0));
    else if (e.key === "End") (e.preventDefault(), move(rows.length - 1));
  };

  const renderRow = (row: T, i: number, style?: React.CSSProperties) => {
    const k = getKey(row);
    const selected = k === selectedKey;
    return (
      <div
        key={k}
        role="row"
        aria-rowindex={i + 2}
        aria-selected={onRowClick ? selected : undefined}
        onClick={onRowClick ? () => onRowClick(row, i) : undefined}
        style={{ gridTemplateColumns: template, height: rowHeight, ...style }}
        className={cx(
          "grid items-center gap-3 border-b border-line px-3 text-sm",
          onRowClick && "cursor-pointer",
          selected ? "bg-raised shadow-[inset_2px_0_0_var(--c-trace)]" : "hover:bg-raised/60"
        )}
      >
        {columns.map((c) => (
          <div key={c.key} role="gridcell" className={cx("min-w-0 truncate", c.align === "right" && "text-right")}>
            {c.render(row)}
          </div>
        ))}
      </div>
    );
  };

  return (
    <div className="glass overflow-hidden rounded-md">
      <div
        ref={scrollRef}
        role="grid"
        aria-label={label}
        aria-rowcount={rows.length + 1}
        tabIndex={onRowClick ? 0 : undefined}
        onKeyDown={onKeyDown}
        style={{ maxHeight }}
        className="overflow-auto outline-offset-[-2px]"
      >
        <div
          role="row"
          aria-rowindex={1}
          style={{ gridTemplateColumns: template }}
          className="kicker sticky top-0 z-10 grid h-8 items-center gap-3 border-b border-line-strong bg-solid px-3"
        >
          {columns.map((c) => (
            <div key={c.key} role="columnheader" className={cx("truncate", c.align === "right" && "text-right")}>
              {c.header}
            </div>
          ))}
        </div>

        {loading ? (
          <TableSkeleton rowHeight={rowHeight} />
        ) : rows.length === 0 ? (
          <div className="p-4">{empty}</div>
        ) : virtual ? (
          <div style={{ height: v.getTotalSize(), position: "relative" }}>
            {v.getVirtualItems().map((vr) =>
              renderRow(rows[vr.index], vr.index, {
                position: "absolute",
                top: 0,
                left: 0,
                width: "100%",
                transform: `translateY(${vr.start}px)`,
              })
            )}
          </div>
        ) : (
          rows.map((r, i) => renderRow(r, i))
        )}
      </div>
      {footer && <div className="border-t border-line px-3 py-1.5 text-xs text-text-3">{footer}</div>}
    </div>
  );
}
