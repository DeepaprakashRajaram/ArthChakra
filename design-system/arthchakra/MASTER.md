# ArthChakra — Design System MASTER

> Status: **PROPOSAL** — awaiting sign-off before any component is rebuilt.
> Stack: Tauri 2 · React 19 · Tailwind CSS v4 (`@theme`) · @xyflow/react · lucide-react
> Users: Cyber-crime Investigating Officers (Inspector / SI rank) and analysts at a cell desk,
> on 1366–1920px desktop screens and long sessions, often under "golden hour" time pressure.
> Outputs end up in court (BSA s.63) and in bank freeze notices (BNSS s.94/106).

> **Update (Obsidian & Lime theme):** the palette, typography and surface model below were superseded by the
> user-specified "Obsidian & Lime" glass theme. Source of truth is now `src/index.css`:
> shell `#000`, obsidian `#0c0c0c`, glass `rgba(255,255,255,.03)` + 16px blur + `rgba(255,255,255,.1)` border,
> accent lime `#ccff00` (dark) / olive `#3b4d00` (light), emerald `#10b981`-family for low risk/credit,
> Space Grotesk (headings -0.06em, body) + JetBrains Mono (data, uppercase tracked labels),
> 60px grid, 15% grain, blurred glow spheres. Risk colours stay separate from the accent.
> Sections 3 (type), 2 (colour) and 4 (surfaces) below are historical. Layout, component and a11y rules still apply.

---

## 1. Direction: "Case File"

The app is an evidence instrument: think of a well-kept case diary or a bank ledger.
It is not a SaaS dashboard or a hacker terminal.

Three rules decide every choice:

1. **The chrome is monochrome, and colour is evidence.** Panels, nav, buttons and borders use only
   warm graphite and paper tones. Colour appears *only* when it carries forensic meaning:
   risk severity, money direction, verification state, or the traced flow path.
   If something is coloured, the officer should be able to ask "what does that colour mean?" and get an answer.
2. **Identifiers are typeset like exhibits.** Every account number, UTR/RRN, SHA-256, FIR number and
   amount is in IBM Plex Mono with tabular figures. Prose is in Plex Sans. You can tell data from
   description at a glance.
3. **The pipeline is the navigation.** The 7 stages are a real progression with done / current /
   blocked states. They are not a flat menu with count badges.

What we are explicitly *not* doing: gradients, glows, glassmorphism, rainbow tier pills, KPI-card rows of
vanity counts, "Sparkles" icons on demo buttons, neon cyber-green, and uppercase statute jargon in every title.

---

## 2. Color tokens

Neutrals are warm graphite (a slight yellow-grey) and replace the current Tailwind slate blue-grey.
That one change makes the app look like a different product.

### 2.1 Dark (default)

| Token | Hex | Use | Contrast |
|---|---|---|---|
| `--c-canvas` | `#101113` | App background | — |
| `--c-surface` | `#16181B` | Panels, rail, tables | — |
| `--c-raised` | `#1D2024` | Drawer, popover, hovered row | — |
| `--c-sunken` | `#0B0C0E` | Inputs, code wells, graph canvas | — |
| `--c-line` | `#26292E` | Hairline dividers (decorative) | — |
| `--c-line-strong` | `#62676F` | Input/control boundaries | 3.12 on surface ✔ (1.4.11) |
| `--c-text` | `#ECEAE4` | Primary text ("paper") | 14.8 on surface |
| `--c-text-2` | `#B4B1A8` | Secondary text | 8.3 |
| `--c-text-3` | `#8E8B83` | Meta, captions, placeholders | 5.2 |
| `--c-trace` | `#5CC8E0` | **The only interactive accent**: focus ring, selection, traced flow edges | 9.1 |
| `--c-trace-fg` | `#0B0C0E` | Text on trace fill | 10.1 |
| `--c-risk-critical` | `#F2674B` | Vermilion: CRITICAL risk, freeze approval, cycle edges, errors | 5.8 |
| `--c-risk-high` | `#E0A43A` | Ochre: HIGH risk, balance break, warnings | 8.1 |
| `--c-risk-medium` | `#9AA6B5` | Steel: MEDIUM risk (deliberately low-chroma) | 7.2 |
| `--c-risk-low` | `#7DB592` | Sage: LOW risk / verified / hash OK | 7.5 |
| `--c-credit` | = `--c-risk-low` | Money in (always paired with a `+` sign) | |
| `--c-debit` | = `--c-text` | Money out (paired with a `−` sign; not red, because a debit is not a crime) | |

### 2.2 Light ("paper")

| Token | Hex | Contrast on surface |
|---|---|---|
| `--c-canvas` | `#F4F2EC` | — |
| `--c-surface` | `#FBFAF7` | — |
| `--c-raised` | `#FFFFFF` | — |
| `--c-sunken` | `#ECE9E1` | — |
| `--c-line` | `#E2DED3` | — |
| `--c-line-strong` | `#8C8576` | 3.51 ✔ |
| `--c-text` | `#17181A` | 17.0 |
| `--c-text-2` | `#45464A` | 9.0 |
| `--c-text-3` | `#66655F` | 5.6 |
| `--c-trace` | `#0A6F84` | 5.6 |
| `--c-trace-fg` | `#FFFFFF` | |
| `--c-risk-critical` | `#B8321A` | 5.7 |
| `--c-risk-high` | `#8F5F00` | 5.3 |
| `--c-risk-medium` | `#4E5A69` | 6.7 |
| `--c-risk-low` | `#2F6E48` | 5.8 |

All text and status colours were checked to WCAG 2.2 AA (≥4.5:1 for text, ≥3:1 for control borders) on canvas, surface and raised.

### 2.3 Tints (derived, never hand-picked)
Tinted backgrounds for badges and inline alerts use `color-mix(in oklab, var(--c-risk-*) 14%, transparent)`.
The border is the same token at 40%. This removes every hard-coded `bg-rose-500/15` and `border-amber-500/40` in the codebase.

### 2.4 Primary action
The primary button is **inverted ink**: `--c-text` fill with `--c-canvas` text. Trace cyan is *not* the CTA colour.
That keeps cyan meaning "selected / traced" and nothing else. There is exactly one destructive-weight action in
the app, **Approve freeze**, and it uses the critical token with a confirm step.

---

## 3. Typography

| Role | Family | Notes |
|---|---|---|
| UI / prose | **IBM Plex Sans Variable** | Built for engineering and finance work; it has an institutional feel without looking corporate |
| Data | **IBM Plex Mono** (400/500/600) | Accounts, UTRs, hashes, amounts, timestamps |

* **Self-hosted** via `@fontsource-variable/ibm-plex-sans` and `@fontsource/ibm-plex-mono`. The app is air-gapped,
  so **no Google Fonts CDN** (the generator's suggested `@import url(...)` is rejected).
* `font-variant-numeric: tabular-nums slashed-zero` on every mono and numeric cell, so 0/O and 1/l are never ambiguous in a UTR.

### Scale (dense desktop, base 13px)
| Token | Size / line | Weight | Use |
|---|---|---|---|
| `text-kicker` | 11 / 16, +0.08em, uppercase | 600 | Stage kicker ("04 · LEDGER"), column headers. **The only size below 12px.** |
| `text-xs` | 12 / 16 | 400–500 | Meta, hints, badges |
| `text-sm` | 13 / 20 | 400–500 | **Body / table cells** (default) |
| `text-base` | 14 / 22 | 400 | Inputs, drawer prose |
| `text-lg` | 16 / 24 | 600 | Panel titles |
| `text-xl` | 20 / 28 | 600, −0.01em | Page title |
| `text-display` | 28 / 32 | 500 mono | Hero figure only (traced ₹ total) |

All `text-[10px]` and `text-[11px]` currently in the code are removed.

---

## 4. Spacing, radius, elevation

* **Spacing:** 4px base. Allowed steps are `1 2 3 4 6 8 12` (4, 8, 12, 16, 24, 32, 48px). Nothing else.
* **Density:** table row height 36px (compact) / 44px (comfortable toggle later); control height 32px; primary 36px.
* **Radius:** `--r-xs 2px` (badges, cells, kbd) · `--r-sm 4px` (controls) · `--r-md 6px` (panels, drawer). No `rounded-full` pills except status dots.
* **Elevation:** hairline borders do the work. Shadow appears only on overlays: `--shadow-overlay: 0 12px 32px -8px rgb(0 0 0 / .5)`.
* **Surface ladder:** canvas → surface (panels) → raised (overlays). Sunken is for wells and inputs. A panel never contains another bordered panel ("card in card" is banned).

---

## 5. Layout pattern

```
┌──────────┬──────────────────────────────────────────────────────────┐
│ RAIL     │ CASE HEADER  FIR 0412/2026 · Cyber PS Bengaluru · IO …   │ 48px
│ 220px    ├──────────────────────────────────────────────────────────┤
│          │ 04 · LEDGER                                   [actions]  │ page header
│ ● 1 Case │ Unified ledger                                           │
│ ● 2 Evid │ 312 rows across 6 accounts                               │
│ ◐ 3 OCR 4│──────────────────────────────────────────────────────────│
│ ○ 4 Ledg │ toolbar (search · segmented filters)                     │
│ ○ 5 Flow │ ┌──────────────────────────────────┬────────────────────┐│
│ ○ 6 Mule │ │ primary data (table/graph)        │ detail panel 360px ││
│ ○ 7 Expo │ │                                  │ (in-flow, no modal)││
│          │ └──────────────────────────────────┴────────────────────┘│
│ offline ·│                                                          │
│ audit ok │                                                          │
└──────────┴──────────────────────────────────────────────────────────┘
```

* **Rail:** a stepper, not a menu. Each stage shows ● done / ◐ needs attention (with count) / ○ not yet / current.
  Stages that cannot run yet are announced as "Needs evidence" but **stay clickable** (no dead ends).
  The footer holds a quiet system line: `Offline · ONNX local · Audit chain ✓`.
* **Case header** replaces TopBar. It holds case identity in mono, a case switcher, the single
  "Run trace + scoring" action and the theme toggle (icon-only, labelled). The four-number stat strip is deleted
  because the rail already shows those counts.
* **Detail panel:** on Triage and Flow, account explainability moves from a full-screen modal drawer to an **in-flow right panel**,
  so the officer can compare the table or graph with the explanation side by side. Below 1280px it falls back to an overlay drawer.
* **Breakpoints:** desktop-first (Tauri min window 1100×700). Below 1100 the rail collapses to a 56px icon rail with tooltips.

---

## 6. Components (to build in `src/ui/`)

| Component | Replaces | Key decisions |
|---|---|---|
| `Button` (`primary · secondary · ghost · danger`, `sm · md`) | ~25 ad-hoc button class strings | `cva`-style variant map; loading state keeps its width; `aria-busy` |
| `IconButton` | theme toggle, drawer close | Required `label` prop and a 32px hit area |
| `Field` + `Input` / `Select` / `Textarea` | inline labels | Visible label, hint, error slot with `aria-describedby` and `aria-invalid` |
| `Segmented` | ledger tabs, ledger filters, disposition filter | `role="radiogroup"` or `tablist` with arrow-key roving |
| `RiskBadge` | `BADGE`, `SEVERITY_STYLE`, `TIER_PILL` | Glyph + word + %: `▲ CRITICAL 91`. Colour is never the only cue |
| `RiskMeter` | feature bars | 4px bar on the risk ramp, with the value in mono |
| `Money` | scattered `formatPaiseInr` | Sign (+/−), mono, right-aligned, optional direction colour |
| `Mono` / `Hash` | raw hash strings | Middle-truncated `a3f9…c21e`, full value in a title, copy button |
| `Panel` / `PanelHeader` | ~20 `bg-[var(--bg-surface)] border…` | One bordered surface primitive |
| `DataTable` primitives | 4 hand-rolled tables | Sticky header, `aria-sort`, row focus, 36px rows |
| `EmptyState` | 3 inconsistent ones | States what's missing, why, and the one action that fixes it (links to the stage) |
| `InlineAlert` + `Toast` | raw `String(e)` banner | Human summary, expandable technical detail, dismissible, `role="alert"` |
| `Sheet` (drawer) | `RiskExplainDrawer` shell | Focus trap, initial focus, focus returned to trigger, `inert` background, Esc |
| `Kbd` | inline kbd | — |
| `StageHeader` | 7 different `<h2>` blocks | Kicker + title + description + actions slot |

The `--c-*` tokens are registered through Tailwind v4 `@theme`, so components write `bg-surface text-text-2 border-line`.
There is no `bg-[var(--…)]` anywhere and zero raw palette classes (`slate-*`, `rose-*`, `amber-*`, …).

---

## 7. Data-vis rules (Flow graph & triage)

* **Account node:** a ledger card 232×72. It has a 3px left stripe in the risk colour, the account id in mono on line 1,
  `BANK · TIER · ROLE` as plain `text-3` words on line 2, and inflow in mono on the right. The rainbow tier pills are removed.
* **Edges:** default `--c-line-strong` at 1px. Attributed flow uses `--c-trace`, with width scaled by amount (1–4px, log).
  Cycles use `--c-risk-critical` and are dashed. **Only cycle edges animate**, and they don't animate under reduced motion.
* **Selection:** non-reachable nodes drop to 25% opacity. The selected node gets a 2px trace outline.
* **Legend:** always visible, bottom-left. It explains the stripe, edge colours and dash style.
* **Time scrubber:** a full-width timeline under the canvas with IST tick labels and keyboard support (←/→ step, Shift for ×10). It replaces the bare `<input type=range>` hidden in a header row.

---

## 8. Motion

| Interaction | Duration | Easing |
|---|---|---|
| Hover / press colour | 120ms | `ease-out` |
| Segmented / tab indicator | 160ms | `cubic-bezier(.2,.8,.2,1)` |
| Sheet enter / exit | 220ms / 160ms | `cubic-bezier(.2,.8,.2,1)` / `ease-in` |
| Toast | 180ms fade + 4px rise | |

No scroll reveals and no GSAP (rejected from the generator output because this is a desktop tool, not a landing page).
Everything honours `prefers-reduced-motion`. Only `transform` and `opacity` are animated.

---

## 9. Voice & copy

* Titles are short and in sentence case: "Evidence locker", "Unified ledger", "Mule triage", "Export bundle".
  Statute references move to the kicker or description (`BSA s.63 · SHA-256 sealed`).
* Buttons are verb-first and plain: "Ingest files", "Run scoring", "Approve freeze", "Generate bundle".
* Model names (EIF, GraphSAGE/GAT, ONNX) stay inside the explainability panel. Elsewhere they are noise to an IO.
* Error copy says what failed, what still worked, and what to do next. Stack-trace text goes behind "Details".

---

## 10. Engineering guardrails (React / a11y)

* Every interactive element has a visible focus style: a 2px `--c-trace` ring with 2px offset.
* Hit area is ≥32px on desktop controls and ≥24px for table-inline actions, with 8px gaps.
* Toggle buttons use `aria-pressed`. The nav uses `aria-current="step"`. Tabs use `role="tablist"` with roving tabindex.
* Every list or table has empty, loading (skeleton rows at real row height, so no layout shift) and error states.
* `memo` row components get stable callbacks. Graph layout is memoised on **topology only**, and selection styling is applied in a separate cheap pass.
