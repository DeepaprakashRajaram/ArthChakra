import { useCallback, useEffect, useMemo, useState, type FormEvent } from "react";
import { RefreshCw, UserPlus, Wand2 } from "lucide-react";
import { api, type OfficerRecord, type SessionInfo } from "../api/tauri";
import { PasswordInput } from "../components/PasswordInput";
import { generatePassword } from "../lib/password";
import {
  Button,
  ConfirmDialog,
  DataTable,
  Dialog,
  Field,
  Hash,
  InlineAlert,
  Input,
  Segmented,
  StageHeader,
  SuccessNote,
  type Column,
} from "../ui";

type Role = "admin" | "officer";

type Pending =
  | { kind: "create" }
  | { kind: "reset"; officer: OfficerRecord }
  | { kind: "active"; officer: OfficerRecord }
  | { kind: "role"; officer: OfficerRecord };

const clean = (e: unknown) => String(e).replace(/^Error:\s*/, "");

function StatusCell({ o }: { o: OfficerRecord }) {
  if (!o.active) return <span className="text-text-3">Disabled</span>;
  if (o.locked) return <span className="text-high">Locked out</span>;
  if (o.must_change_password) return <span className="text-text-2">Awaiting first sign-in</span>;
  return <span className="text-low">Active</span>;
}

/** Create / reset share one form: the admin sets (or generates) a temporary password to hand over. */
function CredentialDialog({
  pending,
  onClose,
  onDone,
}: {
  pending: Extract<Pending, { kind: "create" | "reset" }>;
  onClose: () => void;
  onDone: (message: string) => void;
}) {
  const create = pending.kind === "create";
  const [username, setUsername] = useState("");
  const [displayName, setDisplayName] = useState("");
  const [role, setRole] = useState<Role>("officer");
  const [temp, setTemp] = useState(() => generatePassword());
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [issued, setIssued] = useState<string | null>(null);

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      if (pending.kind === "create") {
        await api.createOfficer({ username, displayName, role, tempPassword: temp });
      } else {
        await api.resetOfficerPassword({ officerId: pending.officer.officer_id, tempPassword: temp });
      }
      setIssued(temp);
      onDone(create ? `Account ${username.trim().toLowerCase()} created.` : `Password reset for ${pending.officer.username}.`);
    } catch (err) {
      setError(clean(err));
    } finally {
      setBusy(false);
    }
  };

  if (issued) {
    return (
      <Dialog
        open
        title="Temporary password issued"
        description="Give it to the officer in person. It is shown once and they must replace it at first sign-in."
        onClose={onClose}
        footer={
          <Button variant="primary" onClick={onClose} data-autofocus>
            Done
          </Button>
        }
      >
        <div className="rounded-sm bg-sunken px-3 py-2.5 text-center">
          <span className="num text-lg font-semibold tracking-wide text-trace" data-testid="issued-password">
            {issued}
          </span>
        </div>
        <p className="mt-2 text-center text-xs text-text-3">
          <Hash value={issued} head={32} tail={0} copy />
        </p>
      </Dialog>
    );
  }

  return (
    <Dialog
      open
      title={create ? "Add officer" : `Reset password for ${pending.kind === "reset" ? pending.officer.username : ""}`}
      description={
        create
          ? "They sign in with a temporary password and must choose their own."
          : "Their current password stops working and any lockout is cleared."
      }
      onClose={onClose}
    >
      <form onSubmit={submit} noValidate className="space-y-4">
        {error && (
          <p role="alert" className="tint-critical rounded-sm border px-3 py-2 text-sm">
            {error}
          </p>
        )}
        {create && (
          <>
            <Field label="Name and rank">
              <Input value={displayName} onChange={(e) => setDisplayName(e.target.value)} autoComplete="off" data-autofocus />
            </Field>
            <Field label="Username" hint="3–32 characters: letters, digits, dot, dash, underscore.">
              <Input mono value={username} onChange={(e) => setUsername(e.target.value)} autoComplete="off" autoCapitalize="off" />
            </Field>
            <div className="space-y-1">
              <p className="text-xs font-medium text-text-2" id="role-label">
                Role
              </p>
              <Segmented
                label="Role"
                value={role}
                onChange={setRole}
                options={[
                  { value: "officer", label: "Officer" },
                  { value: "admin", label: "Administrator" },
                ]}
              />
              <p className="text-xs text-text-3">Administrators can manage officer accounts. Both roles can work cases.</p>
            </div>
          </>
        )}
        <Field label="Temporary password" hint="Generated for you. Edit it if you prefer.">
          <div className="flex gap-2">
            <div className="min-w-0 flex-1">
              <PasswordInput value={temp} onChange={setTemp} autoComplete="new-password" revealed />
            </div>
            <Button icon={<Wand2 className="h-3.5 w-3.5" aria-hidden />} onClick={() => setTemp(generatePassword())}>
              Generate
            </Button>
          </div>
        </Field>
        <div className="flex justify-end gap-2 pt-1">
          <Button onClick={onClose}>Cancel</Button>
          <Button type="submit" variant="primary" loading={busy} disabled={!temp || (create && (!username.trim() || !displayName.trim()))}>
            {create ? "Create account" : "Reset password"}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

export function OfficerAdmin({ me }: { me: SessionInfo }) {
  const [officers, setOfficers] = useState<OfficerRecord[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [pending, setPending] = useState<Pending | null>(null);
  const [busy, setBusy] = useState(false);

  const refresh = useCallback(async () => {
    setLoading(true);
    try {
      setOfficers(await api.listOfficers());
      setError(null);
    } catch (e) {
      setError(clean(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    refresh();
  }, [refresh]);

  const close = useCallback(() => setPending(null), []);

  const act = useCallback(
    async (fn: () => Promise<void>, message: string) => {
      setBusy(true);
      setError(null);
      try {
        await fn();
        setNotice(message);
        setPending(null);
        await refresh();
      } catch (e) {
        setError(clean(e));
        setPending(null);
      } finally {
        setBusy(false);
      }
    },
    [refresh]
  );

  const columns = useMemo<Column<OfficerRecord>[]>(
    () => [
      {
        key: "who",
        header: "Officer",
        width: "minmax(0,1.4fr)",
        render: (o) => (
          <span>
            <span className="font-medium">{o.display_name}</span>
            {o.officer_id === me.officer_id && <span className="ml-2 text-xs text-text-3">(you)</span>}
            <span className="num ml-2 text-xs text-text-2">{o.username}</span>
          </span>
        ),
      },
      { key: "role", header: "Role", width: "120px", render: (o) => <span>{o.role === "admin" ? "Administrator" : "Officer"}</span> },
      { key: "status", header: "Status", width: "170px", render: (o) => <StatusCell o={o} /> },
      {
        key: "actions",
        header: "Actions",
        width: "minmax(300px,1.6fr)",
        render: (o) => {
          if (o.officer_id === me.officer_id) return <span className="text-xs text-text-3">Use Change password in the header</span>;
          return (
            <div className="flex flex-wrap items-center gap-1.5">
              {o.locked && (
                <Button size="sm" onClick={() => act(() => api.unlockOfficer({ officerId: o.officer_id }), `${o.username} unlocked.`)}>
                  Unlock
                </Button>
              )}
              <Button size="sm" onClick={() => setPending({ kind: "reset", officer: o })}>
                Reset password
              </Button>
              <Button size="sm" onClick={() => setPending({ kind: "role", officer: o })}>
                {o.role === "admin" ? "Make officer" : "Make admin"}
              </Button>
              <Button size="sm" variant={o.active ? "ghost" : "secondary"} onClick={() => setPending({ kind: "active", officer: o })}>
                {o.active ? "Disable" : "Enable"}
              </Button>
            </div>
          );
        },
      },
    ],
    [me.officer_id, act]
  );

  return (
    <div className="max-w-5xl space-y-5">
      <StageHeader
        title="Officer accounts"
        description="Administrators create and manage who can sign in. Every account's actions are attributed to it in the audit chain."
        actions={
          <>
            <Button icon={<RefreshCw className="h-3.5 w-3.5" aria-hidden />} onClick={refresh} disabled={loading}>
              Refresh
            </Button>
            <Button variant="primary" icon={<UserPlus className="h-3.5 w-3.5" aria-hidden />} onClick={() => setPending({ kind: "create" })}>
              Add officer
            </Button>
          </>
        }
      />

      {error && <InlineAlert message={error} onDismiss={() => setError(null)} />}
      {notice && <SuccessNote>{notice}</SuccessNote>}

      <DataTable
        label="Officer accounts"
        columns={columns}
        rows={officers}
        getKey={(o) => o.officer_id}
        loading={loading && officers.length === 0}
        rowHeight={48}
        empty={<p className="text-sm text-text-2">No accounts yet.</p>}
        footer={`${officers.length} account${officers.length === 1 ? "" : "s"} · at least one active administrator must always remain`}
      />

      {pending && (pending.kind === "create" || pending.kind === "reset") && (
        <CredentialDialog
          key={pending.kind === "reset" ? pending.officer.officer_id : "create"}
          pending={pending}
          onClose={() => {
            close();
            refresh();
          }}
          onDone={setNotice}
        />
      )}

      <ConfirmDialog
        open={pending?.kind === "active"}
        danger={pending?.kind === "active" && pending.officer.active}
        busy={busy}
        title={pending?.kind === "active" ? `${pending.officer.active ? "Disable" : "Enable"} ${pending.officer.username}?` : ""}
        body={
          pending?.kind === "active" && pending.officer.active
            ? "They will no longer be able to sign in. Their past actions stay in the audit chain."
            : "They will be able to sign in again with their current password."
        }
        confirmLabel={pending?.kind === "active" && pending.officer.active ? "Disable account" : "Enable account"}
        onClose={close}
        onConfirm={() => {
          if (pending?.kind !== "active") return;
          const o = pending.officer;
          act(() => api.setOfficerActive({ officerId: o.officer_id, active: !o.active }), `${o.username} ${o.active ? "disabled" : "enabled"}.`);
        }}
      />

      <ConfirmDialog
        open={pending?.kind === "role"}
        busy={busy}
        title={pending?.kind === "role" ? `Make ${pending.officer.username} ${pending.officer.role === "admin" ? "an officer" : "an administrator"}?` : ""}
        body={
          pending?.kind === "role" && pending.officer.role === "admin"
            ? "They will lose access to account management."
            : "They will be able to create, disable and reset officer accounts."
        }
        confirmLabel="Change role"
        onClose={close}
        onConfirm={() => {
          if (pending?.kind !== "role") return;
          const o = pending.officer;
          const role: Role = o.role === "admin" ? "officer" : "admin";
          act(() => api.setOfficerRole({ officerId: o.officer_id, role }), `${o.username} is now ${role === "admin" ? "an administrator" : "an officer"}.`);
        }}
      />
    </div>
  );
}
