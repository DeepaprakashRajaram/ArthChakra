import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, fireEvent, waitFor } from "@testing-library/react";

vi.mock("../api/tauri", async (orig) => {
  const m = await orig<typeof import("../api/tauri")>();
  return {
    ...m,
    api: {
      ...m.api,
      authStatus: vi.fn(),
      authLogin: vi.fn(),
      authSetup: vi.fn(),
      authLogout: vi.fn().mockResolvedValue(undefined),
      listCases: vi.fn().mockResolvedValue([]),
      authChangePassword: vi.fn(),
      listOfficers: vi.fn().mockResolvedValue([]),
      createOfficer: vi.fn(),
      setOfficerActive: vi.fn(),
      setOfficerRole: vi.fn(),
      resetOfficerPassword: vi.fn(),
      unlockOfficer: vi.fn(),
    },
  };
});

import { api, SESSION_EXPIRED_EVENT, type SessionInfo } from "../api/tauri";
import App from "../App";
import { Workbench } from "../Workbench";
import { OfficerAdmin } from "../pages/OfficerAdmin";
import { generatePassword } from "../lib/password";

const OFFICER: SessionInfo = {
  officer_id: "o1",
  username: "insp.rao",
  display_name: "Insp. Kavita Rao",
  role: "admin",
  must_change_password: false,
};
const status = (over: Partial<Awaited<ReturnType<typeof api.authStatus>>>) =>
  vi.mocked(api.authStatus).mockResolvedValue({ initialized: true, session: null, idle_timeout_secs: 900, ...over });
const wb = () => (
  <Workbench officer={OFFICER} theme="dark" onToggleTheme={() => {}} onLock={() => {}} onOfficerUpdate={() => {}} />
);

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});
import { MuleTriageQueue } from "../pages/MuleTriageQueue";
import { UnifiedLedger } from "../pages/UnifiedLedger";
import { formatPaiseInr, getRiskSeverity } from "../types/arthchakra";

describe("ArthChakra 7-Stage UI", () => {
  it("formats integer paise to Indian INR and classifies risk severity", () => {
    expect(formatPaiseInr(32_000_000)).toBe("₹3,20,000.00");
    expect(formatPaiseInr(19_764_000)).toBe("₹1,97,640.00");
    expect(formatPaiseInr(1)).toBe("₹0.01");
    expect(getRiskSeverity(0.91)).toBe("CRITICAL");
    expect(getRiskSeverity(0.75)).toBe("HIGH");
    expect(getRiskSeverity(0.50)).toBe("MEDIUM");
    expect(getRiskSeverity(0.20)).toBe("LOW");
  });

  it("renders all 7 investigator stages and switches panels", () => {
    render(wb());
    expect(screen.getByText("ArthChakra")).toBeTruthy();
    expect(screen.getByText("Case Intake & Officer Credentials")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Evidence locker/ }));
    expect(screen.getByText("Section 63 BSA Evidence Locker")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Export bundle/ }));
    expect(screen.getByText(/Section 94\/106 BNSS Freeze/)).toBeTruthy();
  });

  it("toggles between Dark and Light themes", async () => {
    status({ session: OFFICER });
    render(<App />);
    const toggle = await screen.findByLabelText(/Switch to light mode/i);
    expect(document.documentElement.getAttribute("data-theme")).toBe("dark");
    fireEvent.click(toggle);
    expect(document.documentElement.getAttribute("data-theme")).toBe("light");
  });

  it("opens and closes ONNX Risk Explainability Drawer with 14-feature attribution", () => {
    const scores = [
      {
        score_id: "s1",
        account_id: "GRBK0000108:7004120088912",
        model_version: "eif_v1+graphsage_gat_v1_onnx",
        eif_anomaly_score: 0.88,
        gnn_structural_score: 0.94,
        fused_risk_score: 0.91,
        reason_codes: ["Rapid Drawdown: 96.8% outflow within 5 min"],
        io_disposition: "UNREVIEWED" as const,
        features: {
          rdr_5m: 0.968,
          rdr_15m: 0.968,
          rdr_60m: 0.968,
          tvb_1h: 7,
          account_age_days: 10,
          dormancy_gap_days: 0,
          pass_through_symmetry: 0.98,
          fan_in_entropy: 0.95,
          fan_out_entropy: 0.45,
          inter_arrival_cv: 0.2,
          round_amount_ratio: 0.8,
          night_activity_ratio: 0,
          coop_rrb_exit_ratio: 0.5,
          utr_velocity_hops: 1,
        },
      },
    ];
    render(
      <MuleTriageQueue
        scores={scores}
        onRunScoring={vi.fn()}
        onDispose={vi.fn()}
      />
    );

    fireEvent.click(screen.getByText("Explain"));
    expect(screen.getByRole("dialog")).toBeTruthy();
    expect(screen.getByText("14-Feature Attribution")).toBeTruthy();
    expect(screen.getByRole("dialog", { name: "Risk explanation" })).toBeTruthy();
    expect(screen.getByText("RDR (5 min)")).toBeTruthy();

    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("switches UnifiedLedger tabs between Virtualized Ledger, Case Timeline, and UTR & PG Bridges", () => {
    const ledger = {
      accounts: [],
      transactions: [],
      utr_linkages: [
        {
          edge_id: "e1",
          source_account_id: "SBIN0004412:384910220481",
          target_account_id: "HDFC0001842:50200088419201",
          utr_rrn: "629510151201",
          transfer_amount_paise: 10_000_000,
          effective_ts_min_us: 1_792_644_312_000_000,
          effective_ts_max_us: 1_792_644_312_000_000,
          linkage_confidence: 1.0,
          linkage_method: "EXACT_UTR",
        },
      ],
      pg_settlements: [
        {
          pg_record_id: "pg1",
          pg_provider: "RAZORPAY",
          record_kind: "COLLECTION_SETTLEMENT",
          payment_id: "pay_1",
          acquirer_rrn: "629510210411",
          settlement_utr: "HDFCR520261022004812",
          gross_amount_paise: 10_000_000,
          fee_paise: 100_000,
          gst_tax_paise: 18_000,
          net_amount_paise: 9_882_000,
        },
      ],
    };
    render(<UnifiedLedger ledger={ledger} />);
    fireEvent.click(screen.getByRole("tab", { name: /Case Timeline/ }));
    expect(screen.getByText(/UTR: 629510151201/)).toBeTruthy();

    fireEvent.click(screen.getByRole("tab", { name: /UTR & PG Bridges/ }));
    expect(screen.getByText("RAZORPAY")).toBeTruthy();
    expect(screen.getByText("HDFCR520261022004812")).toBeTruthy();
  });
});

describe("Design-system behaviours", () => {
  it("requires a second click to approve a freeze", async () => {
    const onDispose = vi.fn();
    const scores = [
      {
        score_id: "s1",
        account_id: "ACC1",
        model_version: "m",
        eif_anomaly_score: 0.5,
        gnn_structural_score: 0.5,
        fused_risk_score: 0.9,
        reason_codes: ["a", "b"],
        io_disposition: "UNREVIEWED" as const,
        features: undefined,
      },
    ];
    render(<MuleTriageQueue scores={scores} onRunScoring={vi.fn()} onDispose={onDispose} />);
    fireEvent.click(screen.getByRole("button", { name: "Approve freeze" }));
    expect(onDispose).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Confirm freeze" }));
    expect(onDispose).toHaveBeenCalledWith("ACC1", "APPROVED_FREEZE");
  });

  it("shows an actionable empty state when no ledger exists", () => {
    render(<UnifiedLedger ledger={null} onNavigate={vi.fn()} />);
    expect(screen.getByText("No ledger yet")).toBeTruthy();
    expect(screen.getByRole("button", { name: /Go to evidence locker/ })).toBeTruthy();
  });
});


describe("Officer authentication", () => {
  it("first run: creates the first officer, requiring matching passwords", async () => {
    status({ initialized: false });
    vi.mocked(api.authSetup).mockResolvedValue(OFFICER);
    render(<App />);
    expect(await screen.findByRole("heading", { name: "Set up officer access" })).toBeTruthy();

    fireEvent.change(screen.getByLabelText("Name and rank"), { target: { value: "Insp. Kavita Rao" } });
    fireEvent.change(screen.getByLabelText("Username"), { target: { value: "insp.rao" } });
    fireEvent.change(screen.getByLabelText("Password"), { target: { value: "Correct-Horse-9" } });
    fireEvent.change(screen.getByLabelText("Confirm password"), { target: { value: "different" } });
    fireEvent.click(screen.getByRole("button", { name: /Create account/ }));
    expect(await screen.findByText("Passwords do not match.")).toBeTruthy();
    expect(api.authSetup).not.toHaveBeenCalled();

    fireEvent.change(screen.getByLabelText("Confirm password"), { target: { value: "Correct-Horse-9" } });
    fireEvent.click(screen.getByRole("button", { name: /Create account/ }));
    await waitFor(() =>
      expect(api.authSetup).toHaveBeenCalledWith({ username: "insp.rao", displayName: "Insp. Kavita Rao", password: "Correct-Horse-9" })
    );
    expect(await screen.findByText("Case Intake & Officer Credentials")).toBeTruthy();
  });

  it("login failure shows the backend message and clears the password field", async () => {
    status({});
    vi.mocked(api.authLogin).mockRejectedValue("Invalid username or password.");
    render(<App />);
    fireEvent.change(await screen.findByLabelText("Username"), { target: { value: "insp.rao" } });
    const pw = screen.getByLabelText("Password") as HTMLInputElement;
    fireEvent.change(pw, { target: { value: "wrong-password" } });
    fireEvent.click(screen.getByRole("button", { name: "Sign in" }));
    expect((await screen.findByRole("alert")).textContent).toContain("Invalid username or password.");
    expect(pw.value).toBe("");
    expect(screen.queryByText("ArthChakra")).toBeNull();
  });

  it("successful login opens the workbench; Lock returns to sign-in and ends the session", async () => {
    status({});
    vi.mocked(api.authLogin).mockResolvedValue(OFFICER);
    render(<App />);
    fireEvent.change(await screen.findByLabelText("Username"), { target: { value: "insp.rao" } });
    fireEvent.change(screen.getByLabelText("Password"), { target: { value: "Correct-Horse-9" } });
    fireEvent.click(screen.getByRole("button", { name: "Sign in" }));
    expect(await screen.findByText("Insp. Kavita Rao")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Lock" }));
    expect(await screen.findByRole("heading", { name: "Sign in" })).toBeTruthy();
    expect(api.authLogout).toHaveBeenCalled();
  });

  it("locks with a notice when the backend reports the session expired", async () => {
    status({ session: OFFICER });
    render(<App />);
    await screen.findByText("Insp. Kavita Rao");
    act(() => {
      window.dispatchEvent(new Event(SESSION_EXPIRED_EVENT));
    });
    expect(await screen.findByText(/Your session ended/)).toBeTruthy();
  });
});


describe("Officer management", () => {
  const rec = (over: Partial<import("../api/tauri").OfficerRecord>): import("../api/tauri").OfficerRecord => ({
    officer_id: "x",
    username: "x",
    display_name: "X",
    role: "officer",
    active: true,
    locked: false,
    must_change_password: false,
    created_at_utc: "2026-01-01",
    ...over,
  });
  const ROWS = [
    rec({ officer_id: "o1", username: "insp.rao", display_name: "Insp. Kavita Rao", role: "admin" }),
    rec({ officer_id: "o2", username: "si.mehta", display_name: "SI Mehta", locked: true }),
  ];

  it("generated temporary passwords satisfy the backend policy", () => {
    for (let i = 0; i < 50; i++) {
      const p = generatePassword();
      expect(p).toHaveLength(16);
      expect(/[a-z]/.test(p) && /[A-Z]/.test(p) && /[0-9]/.test(p) && /[^A-Za-z0-9]/.test(p)).toBe(true);
    }
    expect(generatePassword()).not.toBe(generatePassword());
  });

  it("only administrators see the Officers button", async () => {
    status({ session: { ...OFFICER, role: "officer" } });
    render(<App />);
    await screen.findByText("Insp. Kavita Rao");
    expect(screen.queryByRole("button", { name: "Officers" })).toBeNull();
    expect(screen.getByRole("button", { name: "Change password" })).toBeTruthy();
  });

  it("lists accounts, protects your own row, and creates an officer with a one-time temporary password", async () => {
    vi.mocked(api.listOfficers).mockResolvedValue(ROWS);
    vi.mocked(api.createOfficer).mockResolvedValue(undefined);
    render(<OfficerAdmin me={OFFICER} />);
    expect(await screen.findByText("SI Mehta")).toBeTruthy();
    expect(screen.getByText("Locked out")).toBeTruthy();
    // own row: no destructive actions
    expect(screen.getAllByRole("button", { name: "Disable" })).toHaveLength(1);

    fireEvent.click(screen.getByRole("button", { name: /Add officer/ }));
    fireEvent.change(screen.getByLabelText("Name and rank"), { target: { value: "SI Patel" } });
    fireEvent.change(screen.getByLabelText("Username"), { target: { value: "si.patel" } });
    fireEvent.click(screen.getByRole("button", { name: "Create account" }));
    await waitFor(() => expect(api.createOfficer).toHaveBeenCalled());
    const args = vi.mocked(api.createOfficer).mock.calls[0][0];
    expect(args).toMatchObject({ username: "si.patel", displayName: "SI Patel", role: "officer" });
    expect((await screen.findByTestId("issued-password")).textContent).toBe(args.tempPassword);
  });

  it("disabling an officer needs confirmation and surfaces backend refusals", async () => {
    vi.mocked(api.listOfficers).mockResolvedValue(ROWS);
    vi.mocked(api.setOfficerActive).mockRejectedValue("At least one active administrator must remain.");
    render(<OfficerAdmin me={OFFICER} />);
    await screen.findByText("SI Mehta");
    fireEvent.click(screen.getByRole("button", { name: "Disable" }));
    expect(api.setOfficerActive).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Disable account" }));
    await waitFor(() => expect(api.setOfficerActive).toHaveBeenCalledWith({ officerId: "o2", active: false }));
    expect((await screen.findByRole("alert")).textContent).toContain("At least one active administrator must remain.");
  });

  it("forces a password change after sign-in with a temporary password", async () => {
    status({ session: { ...OFFICER, must_change_password: true } });
    vi.mocked(api.authChangePassword).mockResolvedValue(OFFICER);
    render(<App />);
    expect(await screen.findByRole("heading", { name: "Choose a new password" })).toBeTruthy();
    expect(screen.queryByText("ArthChakra")).toBeNull(); // workbench is not reachable yet

    fireEvent.change(screen.getByLabelText("Current password"), { target: { value: "Temp-Passw0rd-1" } });
    fireEvent.change(screen.getByLabelText("New password"), { target: { value: "Brand-New-Pass-7" } });
    fireEvent.change(screen.getByLabelText("Confirm new password"), { target: { value: "nope" } });
    fireEvent.click(screen.getByRole("button", { name: /Set password/ }));
    expect(await screen.findByText("Passwords do not match.")).toBeTruthy();
    expect(api.authChangePassword).not.toHaveBeenCalled();

    fireEvent.change(screen.getByLabelText("Confirm new password"), { target: { value: "Brand-New-Pass-7" } });
    fireEvent.click(screen.getByRole("button", { name: /Set password/ }));
    await waitFor(() =>
      expect(api.authChangePassword).toHaveBeenCalledWith({ currentPassword: "Temp-Passw0rd-1", newPassword: "Brand-New-Pass-7" })
    );
    expect(await screen.findByText("Case Intake & Officer Credentials")).toBeTruthy();
  });
});
