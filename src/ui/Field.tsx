import {
  useId,
  type InputHTMLAttributes,
  type ReactElement,
  type SelectHTMLAttributes,
  type TextareaHTMLAttributes,
  cloneElement,
} from "react";
import { cx } from "./cx";

const CONTROL =
  "rounded-sm border bg-sunken text-text text-base px-2.5 h-8 transition-colors duration-100 placeholder:text-text-3 disabled:opacity-50 aria-[invalid=true]:border-critical";

interface FieldProps {
  label: string;
  hint?: string;
  error?: string | null;
  className?: string;
  children: ReactElement<{ id?: string; "aria-describedby"?: string; "aria-invalid"?: boolean }>;
}

/** Visible label + hint + error wired to the control via ids. */
export function Field({ label, hint, error, className, children }: FieldProps) {
  const id = useId();
  const hintId = `${id}-hint`;
  const errId = `${id}-err`;
  const described = [hint && hintId, error && errId].filter(Boolean).join(" ") || undefined;
  return (
    <div className={cx("space-y-1", className)}>
      <label htmlFor={id} className="block text-xs font-medium text-text-2">
        {label}
      </label>
      {cloneElement(children, { id, "aria-describedby": described, "aria-invalid": error ? true : undefined })}
      {hint && !error && (
        <p id={hintId} className="text-xs text-text-3">
          {hint}
        </p>
      )}
      {error && (
        <p id={errId} className="text-xs text-critical">
          {error}
        </p>
      )}
    </div>
  );
}

export function Input({ className, mono, ...rest }: InputHTMLAttributes<HTMLInputElement> & { mono?: boolean }) {
  return (
    <input
      className={cx(CONTROL, "w-full border-line-strong", mono && "num text-sm", className)}
      {...rest}
    />
  );
}

export function Textarea({ className, mono, ...rest }: TextareaHTMLAttributes<HTMLTextAreaElement> & { mono?: boolean }) {
  return (
    <textarea
      className={cx(CONTROL, "w-full h-auto py-2 border-line-strong", mono && "num text-sm", className)}
      {...rest}
    />
  );
}

/** Full width by default; `fit` sizes to content for toolbar filters. */
export function Select({ className, fit, ...rest }: SelectHTMLAttributes<HTMLSelectElement> & { fit?: boolean }) {
  return <select className={cx(CONTROL, fit ? "w-auto" : "w-full", "border-line-strong pr-6", className)} {...rest} />;
}
