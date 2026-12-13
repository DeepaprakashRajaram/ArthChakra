import { useEffect, useState, type FormEvent } from "react";
import { ShieldCheck } from "lucide-react";
import { Button, Field, Input } from "../ui";
import { PasswordInput } from "./PasswordInput";

export interface AuthScreenProps {
  mode: "setup" | "login";
  /** Shown when the session ended on its own, e.g. idle timeout. */
  notice?: string | null;
  onLogin: (username: string, password: string) => Promise<void>;
  onSetup: (args: { username: string; displayName: string; password: string }) => Promise<void>;
}

export function AuthScreen({ mode, notice, onLogin, onSetup }: AuthScreenProps) {
  const setup = mode === "setup";
  const [username, setUsername] = useState("");
  const [displayName, setDisplayName] = useState("");
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [caps, setCaps] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [touched, setTouched] = useState(false);

  // Never keep a password in state longer than a screen lifetime.
  useEffect(() => () => setPassword(""), []);

  const confirmErr = setup && touched && confirm !== password ? "Passwords do not match." : null;

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    setTouched(true);
    setError(null);
    if (setup && confirm !== password) return;
    setBusy(true);
    try {
      if (setup) await onSetup({ username, displayName, password });
      else await onLogin(username, password);
    } catch (err) {
      setError(String(err).replace(/^Error:\s*/, ""));
      setPassword("");
      setConfirm("");
    } finally {
      setBusy(false);
    }
  };

  return (
    <main className="relative z-10 flex min-h-screen items-center justify-center px-4 py-10">
      <div className="anim-fade-up w-full max-w-md">
        <div className="mb-8 space-y-3">
          <div className="flex items-center gap-3">
            <span
              className="flex h-9 w-9 items-center justify-center rounded-sm border border-line-strong text-lg font-semibold"
              aria-hidden
            >
              अ
            </span>
            <p className="kicker">ArthChakra · Offline financial forensics</p>
          </div>
          <h1 className="display text-display text-text">{setup ? "Set up officer access" : "Sign in"}</h1>
          <p className="text-sm text-text-2">
            {setup
              ? "Create the first officer account for this workstation. Credentials are stored only on this device."
              : "Access is limited to authorised officers. Every action is attributed to your account in the audit chain."}
          </p>
        </div>

        <form onSubmit={submit} noValidate className="glass space-y-4 rounded-md p-5" aria-label={setup ? "Create officer account" : "Sign in"}>
          {notice && !error && (
            <p role="status" className="tint-high rounded-sm border px-3 py-2 text-sm">
              {notice}
            </p>
          )}
          {error && (
            <p role="alert" className="tint-critical rounded-sm border px-3 py-2 text-sm">
              {error}
            </p>
          )}

          {setup && (
            <Field label="Name and rank">
              <Input
                value={displayName}
                onChange={(e) => setDisplayName(e.target.value)}
                autoComplete="name"
                placeholder="Insp. Kavita Rao"
                required
              />
            </Field>
          )}
          <Field label="Username" hint={setup ? "3–32 characters: letters, digits, dot, dash, underscore." : undefined}>
            <Input
              value={username}
              onChange={(e) => setUsername(e.target.value)}
              autoComplete="username"
              autoCapitalize="off"
              spellCheck={false}
              autoFocus
              required
              mono
            />
          </Field>
          <Field
            label="Password"
            hint={setup ? "At least 12 characters, with three of: lowercase, uppercase, digits, symbols." : undefined}
          >
            <PasswordInput
              value={password}
              onChange={setPassword}
              autoComplete={setup ? "new-password" : "current-password"}
              onCaps={setCaps}
            />
          </Field>
          {setup && (
            <Field label="Confirm password" error={confirmErr}>
              <PasswordInput value={confirm} onChange={setConfirm} autoComplete="new-password" onCaps={setCaps} />
            </Field>
          )}
          {caps && (
            <p role="status" className="text-xs text-high">
              Caps Lock is on.
            </p>
          )}

          <Button
            type="submit"
            variant="primary"
            loading={busy}
            disabled={!username.trim() || !password || (setup && (!displayName.trim() || !confirm))}
            className="w-full"
          >
            {setup ? "Create account and continue" : "Sign in"}
          </Button>
        </form>

        <p className="mt-5 flex items-center gap-2 text-xs text-text-3">
          <ShieldCheck className="h-3.5 w-3.5" aria-hidden />
          Passwords are hashed with Argon2id. The session locks after 15 minutes of inactivity.
        </p>
      </div>
    </main>
  );
}
