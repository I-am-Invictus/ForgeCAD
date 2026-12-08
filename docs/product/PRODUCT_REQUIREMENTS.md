# ForgeCAD product requirements

- **Status:** Initial draft, 2026-12-08. Every requirement below is traceable to
  established evidence: the original ForgeCAD project rules (archived `AGENTS.md`,
  `docs/architecture/DOCUMENT_MODEL.md`), the foundation decision (ADR-0001), or the
  SolidCraft assessment (`docs/assessment/`). Nothing here is invented; where the
  foundation already provides a capability, that is stated with its evidence.
- **Convention:** each requirement carries a class —
  - **Initial**: required for the first usable personal application.
  - **Future**: an explicit later goal, not part of the first usable version.
  - **Deferred / out of scope**: deliberately excluded (see ADR-0001).
  And a foundation status — what SolidCraft already provides (assessment-verified),
  what must be built, or what is accepted as-is.

## 1. Documents

- **PR-1 (Initial).** The user organizes work as a **document** containing multiple
  Part Studios, one assembly, and drawings. Initially a document is a **workspace
  layer grouping SolidCraft designs** (folder + manifest or container); one SolidCraft
  design file is one Part Studio. Evidence: ADR-0001 decision 5;
  `docs/assessment/DOCUMENT_ARCHITECTURE.md` Approach A.
- **PR-2 (Future).** Live cross-design references: editing a Part Studio updates the
  assembly without an explicit update step. Today cross-design links are
  **snapshot + explicit update** (fingerprint-tracked, cycle-checked,
  runtime-verified: `docs/assessment/DOCUMENT_ARCHITECTURE.md` §1.4). Live references
  require persistent cross-design topology identity, which does not exist yet; they
  are a separate, later ADR-level subsystem.

## 2. Multiple Part Studios

- **PR-3 (Initial).** A document contains several Part Studios, each independently
  modeled. Initially each Part Studio **is** one SolidCraft design (own origin, own
  timeline, own file). Evidence: ADR-0001 decision 5; ForgeCAD archived
  `AGENTS.md` §3.7 ("Documents support multiple independent Part Studios").
- **PR-4 (Future).** Native multi-timeline documents (several Part-Studio histories in
  one file). Explicitly deferred: it is a high-risk rewrite of the doc crate
  (Approach B, `docs/assessment/DOCUMENT_ARCHITECTURE.md` §3), to be attempted only
  with evidence that the PR-3 bridge is insufficient.

## 3. Multiple bodies

- **PR-5 (Initial).** A Part Studio contains multiple independent solid bodies; bodies
  do not implicitly reference each other — relationships are created only by features.
  Provided by the foundation: SolidCraft bodies/components, verified in the workflow
  test. Concept retained from ForgeCAD archived `DOCUMENT_MODEL.md` §1.

## 4. Independent feature histories

- **PR-6 (Initial).** Each Part Studio has **exactly one shared ordered feature
  history**; histories of different Part Studios are independent. Provided by the
  foundation per design: one timeline per SolidCraft design, with rollback marker and
  suppression (`docs/assessment/TECHNICAL_GAP_ANALYSIS.md` §1). Concept retained from
  ForgeCAD archived `AGENTS.md` §3.6.
- **PR-7 (Future).** Per-Part-Studio rollback/suppression across a multi-history
  document (depends on PR-4).

## 5. Sketching and constraints

- **PR-8 (Initial).** 2D sketching with geometric and dimensional constraints, DOF
  reporting, and fully-constrained feedback. Provided and runtime-verified by the
  foundation: `crates/sketch` (837 tests); centered rectangle solved to dof 0 in the
  live app (`docs/assessment/TECHNICAL_GAP_ANALYSIS.md` §1,
  `docs/assessment/MECHANICAL_WORKFLOW_TEST.md` steps 3–5). The original ForgeCAD
  solver semantics (rank-based DOF, redundancy reported not hidden, contradiction as
  the only over-constraint failure — archived ADR-0006) remain the reference
  behavior; the foundation's solver already exceeds them (splines, ellipses, conics,
  text, 3D).

## 6. Parametric features

- **PR-9 (Initial).** The core solid feature set: extrude/cut, revolve/cut, fillet,
  chamfer, shell, draft, holes, patterns, mirror, split — driven by parameters and
  expressions. Provided by the foundation (assessment §1: fillets, holes, patterns
  runtime-verified exact; shell/draft/booleans implemented with tracked edge-case
  limitations). Breadth features the personal product does not need (sheet metal,
  weldments, plastic, cams) are accepted as-is and simply not used.

## 7. Assemblies

- **PR-10 (Initial).** An assembly design instances Part Studios as components and
  connects them with joints/mates. Provided by the foundation at its current maturity:
  occurrences, 13 joint kinds + Onshape-style constraint UX, motion links,
  cross-design insert via `DesignLink` (snapshot semantics, runtime-verified).
  Known maturity gap accepted for now: assemblies are early (4/19 roadmap pieces);
  interference/contact uses bounded tessellation samples, not exact continuous
  collision detection (`docs/assessment/TECHNICAL_GAP_ANALYSIS.md` §2 P1.3).
- **PR-11 (Future).** Assembly maturity parity items: placement rules, fastener
  stacks, weldment corners, live linked sub-assemblies, exact interference checking.

## 8. Drawings

- **PR-12 (Future).** 2D drawings of parts and assemblies: views, dimensions, export.
  The foundation's drawings are implemented but partial: views/dims/balloons/tables/
  revisions/HLR/SVG-PNG-PDF-DXF export exist, GD&T is explicitly provisional and
  non-compliant, HLR covers analytic surfaces exactly but samples splines; many
  commands still planned (`docs/assessment/TECHNICAL_GAP_ANALYSIS.md` §1, §2 P1.2).
  Drawings are **not** part of the first usable version; they are the first gap to
  close in milestone M4 if the product needs them.

## 9. STEP import/export

- **PR-13 (Initial).** STEP import and export with lossless round-trip for analytic
  geometry. Provided and runtime-verified by the foundation: own ISO 10303-21/-42/-242
  reader + AP203/AP242 writer; export 32.9 KB AP242, re-import matched to 14
  significant digits, no warnings (`docs/assessment/MECHANICAL_WORKFLOW_TEST.md`
  steps 11–13; `docs/assessment/TECHNICAL_GAP_ANALYSIS.md` §1). Other interchange
  (IGES, STL, OBJ, 3MF, glTF, DXF, FreeCAD/Rhino) is provided as-is.

## 10. Persistent topology and recomputation

- **PR-14 (Initial).** Within a design, face/edge references survive parameter edits:
  history-driven names, incremental recompute only where needed, unresolvable
  references fail loudly. Provided by the foundation: naming corpus 182/185,
  fingerprint-incremental eval, live proof that a thickness edit re-found the fillet
  edges and the hole attachment (`docs/assessment/MECHANICAL_WORKFLOW_TEST.md`
  steps 10–10b; `docs/assessment/TECHNICAL_GAP_ANALYSIS.md` §1). Accepted residual
  gaps: history naming not yet through sheet-metal/plastic/surface/emboss features;
  across designs only body names + payload hashes (no shared identity space).
- **PR-15 (Initial, carried-over methodology).** Recomputation correctness is checked
  against analytic values in the regression workflow (the assessment's volume-band /
  exact-value pattern), and any performance claim cites a measurement. Source:
  ForgeCAD archived `docs/testing/TEST_STRATEGY.md`, `docs/architecture/PERFORMANCE.md`
  (>20% regression blocks completion).

## 11. Browser-based operation

- **PR-16 (Initial).** The full application runs in the browser (WebAssembly), with
  WebGPU where available and a working WebGL2 fallback. Provided and runtime-verified
  on this host: trunk release build served locally, Chrome 159, full modeling workflow
  through the app's own command bridge plus real mouse/keyboard input; `?webgl`
  fallback verified; zero console errors across all runs
  (`docs/assessment/BROWSER_VALIDATION.md`). Accepted limitations: 77.8 MB gzip wasm
  startup cost; opening a design rebuilds synchronously; WebGPU path unverified on
  real hardware in the assessment environment (manual instructions recorded in
  `BROWSER_VALIDATION.md` §6).

## 12. Local document persistence

- **PR-17 (Initial).** Documents are local files with autosave and crash recovery; no
  cloud dependency. Provided by the foundation: `.sc` ZIP container (content-addressed
  blobs, model cache), stepwise versioned migrations, atomic saves, 5-minute autosave,
  recovery entries; browser OPFS save → reload → reopen verified exact
  (`docs/assessment/TECHNICAL_GAP_ANALYSIS.md` §1, §2 "Not defects"). File-format
  churn policy: this fork's pin defines its format; skipped upstream migrations are
  migrations this fork owns (ADR-0001, Consequences).
- **PR-18 (Deferred / out of scope).** Cloud sync, real-time collaboration, PDM/version
  server, accounts. Source: ForgeCAD archived `KNOWN_LIMITATIONS.md` §1; ADR-0001
  decision 6.

## Cross-cutting requirements (carried over from the original project)

- **PR-19 (Initial).** Never crash on hostile input; kernel failures surface as
  structured, user-visible errors, never silent corruption or partial loads. The
  foundation enforces this (no-unwrap/no-panic lints, hostile-input fuzz over every
  command, loud-failure philosophy — `docs/assessment/TECHNICAL_GAP_ANALYSIS.md` §2).
- **PR-20 (Initial).** The engine remains headless-testable; UI changes do not touch
  CAD code paths ("everything is a command" — the same command ids run from ribbon,
  dialogs, scripts, CLI, control channel and browser API). Source: ForgeCAD archived
  `AGENTS.md` §3.9; foundation architecture (`docs/assessment/UI_CUSTOMIZATION.md`
  §2.5).
- **PR-21 (Initial).** Fork hygiene: pin the upstream, cherry-pick deliberately, keep
  fork changes concentrated in UI/workspace layers, and keep a CLI-runnable regression
  workflow (sketch → extrude → cut → fillet → pattern → edit → recompute → STEP →
  re-import) as a repo asset. Source: ForgeCAD comparison §14.6–14.7, §15.3.