import { useState, type FormEvent } from "react";
import { ShieldCheck } from "lucide-react";
import { Button, Dialog, Field } from "../ui";
import { PasswordInput } from "./PasswordInput";

interface FormProps {
  onSubmit: (current: string, next: string) => Promise<void>;
  submitLabel: string;
  onCancel?: () => void;
  formId?: string;
}

function ChangePasswordForm({ onSubmit, submitLabel, onCancel }: FormProps) {
  const [current, setCurrent] = useState("");
  const [next, setNext] = useState("");
  const [confirm, setConfirm] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [touched, setTouched] = useState(false);
  const mismatch = touched && confirm !== next ? "Passwords do not match." : null;

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    setTouched(true);
    setError(null);
    if (confirm !== next) return;
    setBusy(true);
    try {
      await onSubmit(current, next);
    } catch (err) {
      setError(String(err).replace(/^Error:\s*/, ""));
      setCurrent("");
    } finally {
      setBusy(false);
    }
  };

  return (
    <form onSubmit={submit} noValidate className="space-y-4">
      {error && (
        <p role="alert" className="tint-critical rounded-sm border px-3 py-2 text-sm">
          {error}
        </p>
      )}
      <Field label="Current password">
        <PasswordInput value={current} onChange={setCurrent} autoComplete="current-password" />
      </Field>
      <Field label="New password" hint="At least 12 characters, with three of: lowercase, uppercase, digits, symbols.">
        <PasswordInput value={next} onChange={setNext} autoComplete="new-password" />
      </Field>
      <Field label="Confirm new password" error={mismatch}>
        <PasswordInput value={confirm} onChange={setConfirm} autoComplete="new-password" />
      </Field>
      <div className="flex justify-end gap-2 pt-1">
        {onCancel && <Button onClick={onCancel}>Cancel</Button>}
        <Button type="submit" variant="primary" loading={busy} disabled={!current || !next || !confirm}>
          {submitLabel}
        </Button>
      </div>
    </form>
  );
}

export function ChangePasswordDialog({
  open,
  onClose,
  onSubmit,
}: {
  open: boolean;
  onClose: () => void;
  onSubmit: (current: string, next: string) => Promise<void>;
}) {
  return (
    <Dialog open={open} title="Change password" onClose={onClose}>
      <ChangePasswordForm
        submitLabel="Update password"
        onCancel={onClose}
        onSubmit={async (c, n) => {
          await onSubmit(c, n);
          onClose();
        }}
      />
    </Dialog>
  );
}

/** Full-screen gate shown after sign-in when an administrator issued a temporary password. */
export function ForcedPasswordScreen({
  displayName,
  onSubmit,
  onCancel,
}: {
  displayName: string;
  onSubmit: (current: string, next: string) => Promise<void>;
  onCancel: () => void;
}) {
  return (
    <main className="relative z-10 flex min-h-screen items-center justify-center px-4 py-10">
      <div className="anim-fade-up w-full max-w-md">
        <div className="mb-8 space-y-3">
          <p className="kicker">Signed in as {displayName}</p>
          <h1 className="display text-display text-text">Choose a new password</h1>
          <p className="text-sm text-text-2">
            An administrator issued you a temporary password. Replace it now to continue; nobody else will know the new one.
          </p>
        </div>
        <div className="glass rounded-md p-5">
          <ChangePasswordForm submitLabel="Set password and continue" onSubmit={onSubmit} onCancel={onCancel} />
        </div>
        <p className="mt-5 flex items-center gap-2 text-xs text-text-3">
          <ShieldCheck className="h-3.5 w-3.5" aria-hidden />
          Cancel signs you out without changing anything.
        </p>
      </div>
    </main>
  );
}
