import { useState } from "react";
import { Eye, EyeOff } from "lucide-react";
import { Input } from "../ui";

interface Props {
  value: string;
  onChange: (v: string) => void;
  autoComplete: "current-password" | "new-password";
  onCaps?: (on: boolean) => void;
  /** Start revealed (e.g. a generated temporary password the admin must read out). */
  revealed?: boolean;
  id?: string;
  "aria-describedby"?: string;
  "aria-invalid"?: boolean;
}

export function PasswordInput({ value, onChange, autoComplete, onCaps, revealed, ...rest }: Props) {
  const [show, setShow] = useState(!!revealed);
  return (
    <div className="relative">
      <Input
        {...rest}
        type={show ? "text" : "password"}
        value={value}
        autoComplete={autoComplete}
        spellCheck={false}
        autoCapitalize="off"
        mono={show}
        onChange={(e) => onChange(e.target.value)}
        onKeyUp={onCaps ? (e) => onCaps(e.getModifierState("CapsLock")) : undefined}
        onBlur={onCaps ? () => onCaps(false) : undefined}
        className="pr-9"
      />
      <button
        type="button"
        aria-label={show ? "Hide password" : "Show password"}
        aria-pressed={show}
        onClick={() => setShow((v) => !v)}
        className="absolute right-1 top-1 inline-flex h-6 w-6 items-center justify-center rounded-xs text-text-2 hover:text-text"
      >
        {show ? <EyeOff className="h-4 w-4" aria-hidden /> : <Eye className="h-4 w-4" aria-hidden />}
      </button>
    </div>
  );
}
