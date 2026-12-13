import { memo } from "react";
import { KeyRound, LockKeyhole, Moon, Play, Sun, Users } from "lucide-react";
import type { SessionInfo } from "../api/tauri";
import type { CaseRecord } from "../types/arthchakra";
import { Button, IconButton, Select } from "../ui";

interface Props {
  cases: CaseRecord[];
  activeCase: CaseRecord | null;
  onSelectCase: (id: string) => void;
  theme: "light" | "dark";
  onToggleTheme: () => void;
  officer: SessionInfo;
  onLock: () => void;
  onChangePassword: () => void;
  officersOpen: boolean;
  onToggleOfficers: () => void;
  canTrace: boolean;
  pipelineBusy: boolean;
  onRunPipeline: () => void;
}

export const CaseHeader = memo(function CaseHeader({
  cases,
  activeCase,
  onSelectCase,
  theme,
  onToggleTheme,
  officer,
  onLock,
  onChangePassword,
  officersOpen,
  onToggleOfficers,
  canTrace,
  pipelineBusy,
  onRunPipeline,
}: Props) {
  return (
    <header className="flex h-12 shrink-0 items-center justify-between gap-4 glass border-0 border-b px-5">
      <div className="flex min-w-0 items-center gap-3">
        {activeCase ? (
          <>
            {cases.length > 1 ? (
              <Select
                aria-label="Switch case"
                value={activeCase.case_id}
                onChange={(e) => onSelectCase(e.target.value)}
                fit
                className="num h-7 max-w-56 text-sm font-medium"
              >
                {cases.map((c) => (
                  <option key={c.case_id} value={c.case_id}>
                    {c.fir_number || c.ncrp_ack_no || c.case_id}
                  </option>
                ))}
              </Select>
            ) : (
              <span className="num truncate text-sm font-medium text-text">
                {activeCase.fir_number || activeCase.ncrp_ack_no || activeCase.case_id}
              </span>
            )}
            <span className="hidden truncate text-sm text-text-2 min-[1100px]:inline">
              {activeCase.police_station} · {activeCase.investigating_officer}
            </span>
          </>
        ) : (
          <span className="text-sm text-text-3">No case open</span>
        )}
      </div>

      <div className="flex shrink-0 items-center gap-2">
        {activeCase && canTrace && (
          <Button
            variant="primary"
            loading={pipelineBusy}
            onClick={onRunPipeline}
            icon={<Play className="h-3.5 w-3.5" aria-hidden />}
            title="Detect victim and exit accounts, trace chronological flow, then score every account"
          >
            Trace and score
          </Button>
        )}
        <span className="mx-1 hidden h-5 w-px bg-line sm:block" aria-hidden />
        <span className="hidden max-w-48 truncate text-sm text-text-2 min-[1100px]:inline" title={officer.username}>
          {officer.display_name}
        </span>
        {officer.role === "admin" && (
          <Button
            size="sm"
            variant={officersOpen ? "secondary" : "ghost"}
            aria-pressed={officersOpen}
            onClick={onToggleOfficers}
            icon={<Users className="h-3.5 w-3.5" aria-hidden />}
          >
            Officers
          </Button>
        )}
        <IconButton label="Change password" onClick={onChangePassword}>
          <KeyRound className="h-4 w-4" />
        </IconButton>
        <Button size="sm" variant="ghost" onClick={onLock} icon={<LockKeyhole className="h-3.5 w-3.5" aria-hidden />}>
          Lock
        </Button>
        <IconButton label={`Switch to ${theme === "dark" ? "light" : "dark"} mode`} onClick={onToggleTheme}>
          {theme === "dark" ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
        </IconButton>
      </div>
    </header>
  );
});
