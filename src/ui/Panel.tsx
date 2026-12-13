import type { ReactNode } from "react";
import { AlertCircle, ArrowRight, X } from "lucide-react";
import { cx } from "./cx";
import { Button, IconButton } from "./Button";
import { useState } from "react";

export function Panel({ children, className, as: Tag = "section" }: { children: ReactNode; className?: string; as?: "section" | "div" }) {
  return <Tag className={cx("glass rounded-md", className)}>{children}</Tag>;
}

export function PanelHeader({ title, actions }: { title: string; actions?: ReactNode }) {
  return (
    <div className="flex min-h-10 items-center justify-between gap-3 border-b border-line px-4 py-2">
      <h3 className="text-sm font-semibold text-text">{title}</h3>
      {actions}
    </div>
  );
}

/** Kicker is reserved for the 7 pipeline stages: `04 · LEDGER`. */
export function StageHeader({
  stage,
  kicker,
  title,
  description,
  actions,
}: {
  stage?: number;
  kicker?: string;
  title: string;
  description?: ReactNode;
  actions?: ReactNode;
}) {
  return (
    <header className="flex flex-wrap items-end justify-between gap-x-6 gap-y-3 pb-5">
      <div className="min-w-0 space-y-1">
        {stage !== undefined && kicker && (
          <p className="kicker">
            {String(stage).padStart(2, "0")} · {kicker}
          </p>
        )}
        <h2 className="text-xl font-semibold tracking-tight text-text">{title}</h2>
        {description && <p className="max-w-2xl text-sm text-text-2">{description}</p>}
      </div>
      {actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}
    </header>
  );
}

export function EmptyState({
  title,
  body,
  actionLabel,
  onAction,
}: {
  title: string;
  body: string;
  actionLabel?: string;
  onAction?: () => void;
}) {
  return (
    <div className="flex flex-col items-start gap-3 rounded-md border border-dashed border-line-strong px-6 py-8">
      <div className="space-y-1">
        <p className="text-base font-medium text-text">{title}</p>
        <p className="max-w-lg text-sm text-text-2">{body}</p>
      </div>
      {actionLabel && onAction && (
        <Button variant="secondary" onClick={onAction} icon={<ArrowRight className="h-3.5 w-3.5" />}>
          {actionLabel}
        </Button>
      )}
    </div>
  );
}

export function Skeleton({ className }: { className?: string }) {
  return <div className={cx("skeleton h-4", className)} aria-hidden />;
}

export function TableSkeleton({ rows = 6, rowHeight = 36 }: { rows?: number; rowHeight?: number }) {
  return (
    <div role="status" aria-label="Loading" className="divide-y divide-line">
      {Array.from({ length: rows }, (_, i) => (
        <div key={i} className="flex items-center gap-4 px-3" style={{ height: rowHeight }}>
          <Skeleton className="w-1/4" />
          <Skeleton className="w-16" />
          <Skeleton className="w-1/6" />
          <Skeleton className="flex-1" />
        </div>
      ))}
    </div>
  );
}

/** Human summary up front, raw error behind "Details". */
export function InlineAlert({
  message,
  detail,
  onDismiss,
}: {
  message: string;
  detail?: string;
  onDismiss?: () => void;
}) {
  const [open, setOpen] = useState(false);
  return (
    <div role="alert" className="tint-critical mb-5 flex items-start gap-3 rounded-sm border px-3 py-2.5 text-sm">
      <AlertCircle className="mt-0.5 h-4 w-4 shrink-0" aria-hidden />
      <div className="min-w-0 flex-1 space-y-1">
        <p className="font-medium text-text">{message}</p>
        {detail && (
          <>
            <button
              type="button"
              aria-expanded={open}
              onClick={() => setOpen((v) => !v)}
              className="text-xs text-text-2 underline underline-offset-2 hover:text-text"
            >
              {open ? "Hide details" : "Details"}
            </button>
            {open && <pre className="num whitespace-pre-wrap break-words text-xs text-text-2">{detail}</pre>}
          </>
        )}
      </div>
      {onDismiss && (
        <IconButton label="Dismiss error" onClick={onDismiss} className="-my-1 -mr-1 h-7 w-7">
          <X className="h-4 w-4" />
        </IconButton>
      )}
    </div>
  );
}

export function SuccessNote({ children }: { children: ReactNode }) {
  return <div role="status" className="tint-low rounded-sm border px-3 py-2.5 text-sm">{children}</div>;
}
