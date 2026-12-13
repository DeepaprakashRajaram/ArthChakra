import { useState } from "react";
import { Button, EmptyState, Field, Input, Panel, PanelHeader, StageHeader } from "../ui";
import type { CaseRecord } from "../types/arthchakra";

interface Props {
  cases: CaseRecord[];
  activeCaseId: string | null;
  onCreate: (args: {
    ncrpAckNo?: string;
    firNumber?: string;
    policeStation: string;
    investigatingOfficer: string;
  }) => Promise<void>;
  onSelectCase: (caseId: string) => void;
}

export function CaseCreation({ cases, activeCaseId, onCreate, onSelectCase }: Props) {
  const [ncrpAckNo, setNcrp] = useState("");
  const [firNumber, setFir] = useState("");
  const [policeStation, setStation] = useState("");
  const [investigatingOfficer, setIo] = useState("");
  const [busy, setBusy] = useState(false);
  const [touched, setTouched] = useState(false);

  const stationErr = touched && !policeStation.trim() ? "Enter the police station or cyber cell." : null;
  const ioErr = touched && !investigatingOfficer.trim() ? "Enter the investigating officer." : null;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setTouched(true);
    if (!policeStation.trim() || !investigatingOfficer.trim()) return;
    setBusy(true);
    try {
      await onCreate({
        ncrpAckNo: ncrpAckNo.trim() || undefined,
        firNumber: firNumber.trim() || undefined,
        policeStation: policeStation.trim(),
        investigatingOfficer: investigatingOfficer.trim(),
      });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="max-w-5xl">
      <StageHeader
        stage={1}
        kicker="INTAKE"
        title="Case Intake & Officer Credentials"
        description="Open an isolated local workspace. Every action in it is written to a hash-chained audit log."
      />

      <div className="grid grid-cols-1 items-start gap-6 min-[1100px]:grid-cols-[minmax(0,1.3fr)_minmax(0,1fr)]">
        <Panel>
          <PanelHeader title="New case" />
          <form onSubmit={handleSubmit} noValidate className="grid grid-cols-1 gap-4 p-4 sm:grid-cols-2">
            <Field label="NCRP acknowledgement no." hint="Optional if an FIR number is given">
              <Input mono value={ncrpAckNo} onChange={(e) => setNcrp(e.target.value)} placeholder="NCRP-2026-XX-000000" />
            </Field>
            <Field label="FIR number" hint="Optional if an NCRP number is given">
              <Input mono value={firNumber} onChange={(e) => setFir(e.target.value)} placeholder="FIR 0000/2026" />
            </Field>
            <Field label="Police station or cyber cell" error={stationErr} className="sm:col-span-2">
              <Input
                required
                value={policeStation}
                onChange={(e) => setStation(e.target.value)}
                placeholder="Cyber Crime PS …"
              />
            </Field>
            <Field label="Investigating officer" error={ioErr} className="sm:col-span-2">
              <Input
                required
                value={investigatingOfficer}
                onChange={(e) => setIo(e.target.value)}
                placeholder="Rank and name"
              />
            </Field>
            <div className="flex justify-end sm:col-span-2">
              <Button type="submit" variant="primary" loading={busy}>
                Create case
              </Button>
            </div>
          </form>
        </Panel>

        <Panel>
          <PanelHeader title={`Open a saved case (${cases.length})`} />
          {cases.length === 0 ? (
            <div className="p-4">
              <EmptyState
                title="No saved cases"
                body="Cases you create appear here so you can return to them. Creating one takes you to the evidence locker."
              />
            </div>
          ) : (
            <ul className="max-h-80 divide-y divide-line overflow-y-auto">
              {cases.map((c) => {
                const active = c.case_id === activeCaseId;
                return (
                  <li key={c.case_id} className="flex items-center justify-between gap-3 px-4 py-2.5">
                    <div className="min-w-0">
                      <p className="num truncate text-sm font-medium text-text">
                        {c.fir_number || c.ncrp_ack_no || c.case_id}
                      </p>
                      <p className="truncate text-xs text-text-2">
                        {c.police_station} · {c.investigating_officer}
                      </p>
                    </div>
                    <Button
                      size="sm"
                      variant={active ? "ghost" : "secondary"}
                      aria-current={active ? "true" : undefined}
                      onClick={() => onSelectCase(c.case_id)}
                    >
                      {active ? "Open now" : "Open"}
                    </Button>
                  </li>
                );
              })}
            </ul>
          )}
        </Panel>
      </div>
    </div>
  );
}
