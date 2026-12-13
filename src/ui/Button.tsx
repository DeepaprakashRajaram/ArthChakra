import { forwardRef, type ButtonHTMLAttributes, type ReactNode } from "react";
import { Loader2 } from "lucide-react";
import { cx } from "./cx";

type Variant = "primary" | "secondary" | "ghost" | "danger";
type Size = "sm" | "md";

const VARIANT: Record<Variant, string> = {
  primary: "bg-trace text-trace-fg hover:brightness-110 border border-transparent font-semibold",
  secondary: "bg-surface text-text backdrop-blur-sm border border-line-strong hover:bg-raised",
  ghost: "bg-transparent text-text-2 border border-transparent hover:bg-raised hover:text-text",
  danger: "bg-critical text-canvas border border-transparent hover:opacity-90",
};
const SIZE: Record<Size, string> = {
  sm: "h-7 px-2.5 text-xs gap-1.5",
  md: "h-8 px-3 text-sm gap-2",
};

interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: Variant;
  size?: Size;
  loading?: boolean;
  icon?: ReactNode;
}

export const Button = forwardRef<HTMLButtonElement, ButtonProps>(function Button(
  { variant = "secondary", size = "md", loading, icon, disabled, className, children, type = "button", ...rest },
  ref
) {
  return (
    <button
      ref={ref}
      type={type}
      disabled={disabled || loading}
      aria-busy={loading || undefined}
      className={cx(
        "relative inline-flex items-center justify-center rounded-sm font-medium whitespace-nowrap transition-colors duration-100 ease-out disabled:opacity-50",
        VARIANT[variant],
        SIZE[size],
        className
      )}
      {...rest}
    >
      {/* keep width stable while loading */}
      <span className={cx("inline-flex items-center gap-[inherit]", loading && "invisible")}>
        {icon}
        {children}
      </span>
      {loading && <Loader2 className="absolute h-3.5 w-3.5 animate-spin" aria-hidden />}
    </button>
  );
});

interface IconButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  label: string;
  children: ReactNode;
}
export function IconButton({ label, children, className, type = "button", ...rest }: IconButtonProps) {
  return (
    <button
      type={type}
      aria-label={label}
      title={label}
      className={cx(
        "inline-flex h-8 w-8 items-center justify-center rounded-sm border border-transparent text-text-2 transition-colors duration-100 hover:bg-raised hover:text-text",
        className
      )}
      {...rest}
    >
      {children}
    </button>
  );
}
