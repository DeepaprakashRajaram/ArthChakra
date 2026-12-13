import { useCallback, useEffect, useRef, useState } from "react";
import { api, SESSION_EXPIRED_EVENT, type SessionInfo } from "./api/tauri";
import { AuthScreen } from "./components/AuthScreen";
import { ForcedPasswordScreen } from "./components/ChangePassword";
import { Workbench } from "./Workbench";

type Gate =
  | { state: "loading" }
  | { state: "setup" }
  | { state: "login"; notice?: string }
  | { state: "authed"; officer: SessionInfo };

const DEFAULT_IDLE_MS = 15 * 60 * 1000;

export function Backdrop() {
  return (
    <div className="backdrop" aria-hidden>
      <div className="glow-sphere a" />
      <div className="glow-sphere b" />
    </div>
  );
}

export default function App() {
  const [theme, setTheme] = useState<"light" | "dark">(() => {
    try {
      return localStorage.getItem("arthchakra-theme") === "light" ? "light" : "dark";
    } catch {
      return "dark";
    }
  });
  const [gate, setGate] = useState<Gate>({ state: "loading" });
  const [startupError, setStartupError] = useState<string | null>(null);
  const idleMs = useRef(DEFAULT_IDLE_MS);
  const lastActive = useRef(Date.now());

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", theme);
    try {
      localStorage.setItem("arthchakra-theme", theme);
    } catch {
      // storage unavailable in restricted contexts
    }
  }, [theme]);

  useEffect(() => {
    let live = true;
    api
      .authStatus()
      .then((s) => {
        if (!live) return;
        idleMs.current = s.idle_timeout_secs * 1000;
        if (s.session) setGate({ state: "authed", officer: s.session });
        else setGate({ state: s.initialized ? "login" : "setup" });
      })
      .catch((e) => live && setStartupError(String(e)));
    return () => {
      live = false;
    };
  }, []);

  const lock = useCallback(async (notice?: string) => {
    // Always drop UI state first, then tell the backend; a failed call must never leave the screen unlocked.
    setGate({ state: "login", notice });
    try {
      await api.authLogout();
    } catch {
      // backend session also expires on its own idle timer
    }
  }, []);

  // Lock on idle (UI) and whenever the backend reports the session is gone.
  useEffect(() => {
    if (gate.state !== "authed") return;
    lastActive.current = Date.now();
    const bump = () => {
      lastActive.current = Date.now();
    };
    const events = ["pointerdown", "keydown", "wheel"] as const;
    events.forEach((e) => window.addEventListener(e, bump, { passive: true }));
    const timer = setInterval(() => {
      if (Date.now() - lastActive.current > idleMs.current) lock("Locked after 15 minutes of inactivity.");
    }, 15_000);
    const onExpired = () => lock("Your session ended. Sign in again to continue.");
    window.addEventListener(SESSION_EXPIRED_EVENT, onExpired);
    return () => {
      events.forEach((e) => window.removeEventListener(e, bump));
      clearInterval(timer);
      window.removeEventListener(SESSION_EXPIRED_EVENT, onExpired);
    };
  }, [gate.state, lock]);

  const toggleTheme = useCallback(() => setTheme((t) => (t === "dark" ? "light" : "dark")), []);
  const handleLock = useCallback(() => lock(), [lock]);

  const handleOfficerUpdate = useCallback((officer: SessionInfo) => setGate({ state: "authed", officer }), []);
  const handleForcedChange = useCallback(async (currentPassword: string, newPassword: string) => {
    handleOfficerUpdate(await api.authChangePassword({ currentPassword, newPassword }));
  }, [handleOfficerUpdate]);

  const handleLogin = useCallback(async (username: string, password: string) => {
    const officer = await api.authLogin({ username, password });
    setGate({ state: "authed", officer });
  }, []);

  const handleSetup = useCallback(async (args: { username: string; displayName: string; password: string }) => {
    const officer = await api.authSetup(args);
    setGate({ state: "authed", officer });
  }, []);

  return (
    <>
      <Backdrop />
      {startupError ? (
        <main role="alert" className="relative z-10 flex min-h-screen items-center justify-center px-6">
          <div className="glass max-w-md space-y-2 rounded-md p-5">
            <h1 className="text-lg">ArthChakra could not start</h1>
            <p className="text-sm text-text-2">The local data store did not respond. Close and reopen the application.</p>
            <pre className="num whitespace-pre-wrap text-xs text-text-3">{startupError}</pre>
          </div>
        </main>
      ) : gate.state === "loading" ? (
        <main className="relative z-10 flex min-h-screen items-center justify-center" role="status" aria-label="Loading">
          <span className="kicker">Starting…</span>
        </main>
      ) : gate.state === "authed" && gate.officer.must_change_password ? (
        <ForcedPasswordScreen displayName={gate.officer.display_name} onSubmit={handleForcedChange} onCancel={handleLock} />
      ) : gate.state === "authed" ? (
        <Workbench
          officer={gate.officer}
          theme={theme}
          onToggleTheme={toggleTheme}
          onLock={handleLock}
          onOfficerUpdate={handleOfficerUpdate}
        />
      ) : (
        <AuthScreen
          mode={gate.state}
          notice={gate.state === "login" ? gate.notice : null}
          onLogin={handleLogin}
          onSetup={handleSetup}
        />
      )}
    </>
  );
}
