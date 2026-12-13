# Mock input for testing ArthChakra end to end

All values are synthetic and for local testing only. Start the app with `npm run tauri dev`.

## 1. First launch: create the administrator
| Field | Enter |
|---|---|
| Name and rank | `Insp. Kavita Rao` |
| Username | `insp.rao` |
| Password / Confirm | `Test-Admin-2026!` |

## 2. Officer management (header > Officers)
1. **Add officer**: name `SI Arjun Mehta`, username `si.mehta`, role Officer. Use the generated temporary password, or type `Temp-Officer-2026!`. Note it: it is shown once.
2. **Lock** (top right), then sign in as `si.mehta` with the temporary password.
3. You land on "Choose a new password". Current = the temporary password, new = `Officer-New-2026!`.
4. Confirm there is **no Officers button** for this officer. Lock, sign back in as `insp.rao`.
5. In Officers: Reset password on `si.mehta`, change role, Disable and Enable, and try to disable yourself (refused).
6. Lockout: sign out, enter 5 wrong passwords for `si.mehta` (locked for 5 min). Sign in as admin and click **Unlock**.
7. Policy checks that should be rejected: password `short1A!`, `alllowercaseletters`, one containing the username.

## 3. Case intake (stage 1)
| Field | Enter |
|---|---|
| NCRP acknowledgement no. | `NCRP-2026-KA-089412` |
| FIR number | `FIR 0412/2026` |
| Police station | `Cyber Crime PS Bengaluru` |
| Investigating officer | `Insp. Kavita Rao` |

Also try submitting with station and officer empty (field errors).

## 4. Evidence locker (stage 2)
Click **Fill with demo fixtures**, then **Ingest files**. Password field stays empty. These are the 10 files:
```
/home/dinosaur404/Projects/TNCYB-2026/fixtures/bank_statements/csv/sbi_victim_account.csv
/home/dinosaur404/Projects/TNCYB-2026/fixtures/bank_statements/csv/hdfc_mule_layer1.csv
/home/dinosaur404/Projects/TNCYB-2026/fixtures/bank_statements/csv/icici_mule_layer2.csv
/home/dinosaur404/Projects/TNCYB-2026/fixtures/bank_statements/csv/gramin_coop_mule_layer3.csv
/home/dinosaur404/Projects/TNCYB-2026/fixtures/bank_statements/pdf/axis_mule_layer2_vector.pdf
/home/dinosaur404/Projects/TNCYB-2026/fixtures/bank_statements/pdf/coop_mule_layer3_scanned.pdf
/home/dinosaur404/Projects/TNCYB-2026/fixtures/upi_logs/npci_psp_upi_logs.csv
/home/dinosaur404/Projects/TNCYB-2026/fixtures/upi_logs/upi_dispute_extract.json
/home/dinosaur404/Projects/TNCYB-2026/fixtures/payment_gateway/razorpay_style_settlements.csv
/home/dinosaur404/Projects/TNCYB-2026/fixtures/payment_gateway/cashfree_style_payouts.json
```
Error-state inputs to try: a path that does not exist (`/tmp/nope.csv`), and a directory (`/tmp`).
Expect: 10 sealed files, each with a SHA-256 you can compare to `fixtures/manifest.json`.

## 5. OCR review (stage 3)
Pick a row from the scanned passbook. Edit the narration, set amount to `1250000` (reads as ₹12,500.00), **Confirm and log**. Try `12.5` or `abc` (rejected).

## 6. Ledger (stage 4)
- Search `629510151201` (one UTR), `HDFC`, `rohan.verma92@oksbi`.
- Filters: channel UPI, precision Date only, direction Debits.
- Tabs: Case Timeline, UTR & PG Bridges (should list the Razorpay and Cashfree rows).

## 7. Trace and score
Header **Trace and score** (or stage 5 > **Trace all ends**, stage 6 > **Run scoring**).

Expected results (from `fixtures/ground_truth_scenarios.json`):
- Traced amount: **₹3,20,000.00** (Victim SBI to the aggregator).
- **2 chronological cycles**, **2 rejected decoys** (the 18 Oct ICICI to HDFC ₹45,000 and the 19 Oct Co-op to Axis ₹25,000).
- High risk: `MULE_L1_HDFC` (account age 12 days, 97.8% drawdown) and `MULE_L3_COOP_CSV` (age 10 days, 5-victim burst, 96.8% drawdown).

Things to click: the scrubber slider (Shift+Left/Right steps 10%), Group by bank tier, click a node to isolate, Esc to clear.

## 8. Triage (stage 6)
- Filters All / Unreviewed / Freeze / Hold / Dismissed.
- **Explain** opens the 14-feature panel (side panel at 1366px+, overlay drawer below).
- Approve a freeze on both high-risk accounts: first click arms it ("Confirm freeze"), second click commits. Mark one Hold and one Dismiss.

## 9. Export (stage 7)
- The button is disabled until at least one freeze is approved.
- Export directory `/tmp/arthchakra_export` (must be outside the app's data folder; try one inside it to see the refusal).
- Click **Verify audit chain**, then **Generate bundle**. Expect bank-wise notice files plus a BSA manifest SHA-256.

## 10. Other checks
- Sign in/out: Lock button, and idle lock after 15 minutes.
- Header key icon: change your own password (wrong current password should be refused).
- Theme toggle (sun/moon), and resize the window below 1280px (rail collapses to icons).
