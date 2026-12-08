# ADR-0001 — SolidCraft is the ForgeCAD foundation

- **Status:** Accepted
- **Date:** 2026-12-08
- **Deciders:** project owner, with the evidence of the 2026-12-07 comparison
  (ForgeCAD `docs/SOLIDCRAFT_COMPARISON.md`, `docs/EXECUTIVE_SUMMARY.md`) and the
  2026-12-08 runtime assessment (`docs/assessment/`)
- **Scope:** foundation choice and its immediate consequences. The **workspace
  architecture is deliberately NOT decided here** — that is the next engineering
  phase (milestone M2, `docs/product/ROADMAP.md`).

## Context

ForgeCAD (original implementation: `/home/nmc220/code/ForgeCAD`, archived at `a19a95b`)
was a Rust/WASM browser CAD project at Phase 2 of an 8-phase plan. A two-repository
assessment compared continuing it against adopting SolidCraft (this repository,
baseline `643b185a3f`) as the foundation. The product goal is a personal,
browser-based, Onshape-inspired parametric CAD application
(`docs/product/PRODUCT_VISION.md`).

## Decisions

### 1. SolidCraft is selected as the application foundation

Evidence-based, five facts (full detail in the migration record,
`docs/decisions/MIGRATION-FROM-FORGECAD.md` §3):

1. ForgeCAD's truck kernel cannot reach the product goal (no fillet/chamfer/shell/
   draft/mass-properties/STEP; coplanar boolean failures; panics on coincident
   solids); its documented OCCT fallback cannot build to `wasm32-unknown-unknown` on
   this arm64 host (four verified failure chains).
2. SolidCraft's engine was proven live on this host: the assessment ran
   sketch → extrude → fillet → hole → pattern → parameter edit → recompute → STEP
   export → re-import in the browser app with analytically exact geometry.
3. SolidCraft walked ForgeCAD's exact trajectory (truck first, then replacement) and
   got past the blocker: solidcore (vendored NVIDIA SMLib port, Apache-2.0, safe
   Rust), ~5.0M LOC, ~49k tests, custom STEP stack, CI-enforced wasm build.
4. The document-model mismatch is bridgeable without surgery: one design per Part
   Studio plus a workspace layer (decision 5 below); cross-design insert/update is
   runtime-verified.
5. SolidCraft's weaknesses are real but bounded and tracked (known-failing kernel
   gate, fast upstream, early drawings/assemblies, brand licence on artwork).

### 2. The original ForgeCAD implementation is discontinued

Not merged, not ported. Its kernel choice is a documented dead end for the feature
list (ForgeCAD's own ADR-0003 scheduled a mandatory kernel re-evaluation before
Phase 5; KNOWN_LIMITATIONS KL-005/006/007). The repository is retained **intact as
an archived reference** (`/home/nmc220/code/ForgeCAD`, GitHub
`I-am-Invictus/ForgeCAD`); its useful assets are distilled into this repository's
documentation (migration record §1, §6).

### 3. The existing Rust/egui application is retained

- Desktop and web are the same egui app compiled natively or to wasm; the browser
  build is verified on this host (`docs/assessment/BROWSER_VALIDATION.md`).
- The UI is customizable by design: data-driven ui-kit, tokenized themes, panel
  layout as data, an Onshape keyboard profile already shipped, and an **accepted
  in-repo design** for Onshape-style shells (`docs/design/ui-architecture.md` D4/D5)
  that makes chrome a data choice (`docs/assessment/UI_CUSTOMIZATION.md`).
- Rebuilding the UI in React would cost ~3–5 person-months for a worse day-one UI
  (comparison §13 Option C). The command registry keeps that option alive at all
  times; nothing in this decision closes it.

### 4. The existing kernel and feature engine are retained

solidcore (via the `kernel-api`/`kernel`/`kernel-solidcore` seam), `crates/sketch`,
`crates/doc` and `crates/engine` are kept as-is. They are the strongest, most tested
parts of the foundation (oracle 90/90, kernel corpus with a CI-enforced known-failing
gate, hostile-input fuzzing). The seam is proven real by a second kernel and an
experimental OCCT backend. Do not replace, wrap, or "fix" tracked upstream kernel
failures as first tasks.

### 5. One SolidCraft design per Part Studio is the initial approach

Approach A of `docs/assessment/DOCUMENT_ARCHITECTURE.md`: keep `Document`/`Session`/
timeline exactly as they are; add a thin workspace layer above (file grouping N
designs + one assembly design + drawing sources). Advantages: zero changes to the
293k-LOC doc crate; independent histories, undo, rollback and persistent naming come
for free per Part Studio; reuses proven `insert_design`/`update_links`/`where_used`;
runtime-verified today. Accepted semantics: cross-design references are **snapshot +
explicit update**, not live (PR-2 defers live references to a later ADR-level
subsystem). Approach B (native multi-timeline documents) is rejected as a fork
baseline change: highly invasive, high regression risk.

### 6. Cloud collaboration, MCP product features, and a React rewrite are deferred

- Cloud/collaboration/PDM: the product is personal and local-first (PR-18); the
  original project excluded them from day one.
- MCP/CLI/scripting: dormant infrastructure in the foundation; credited only where it
  enabled verification and will serve regression testing. Not a product priority.
- React rewrite: deferred (decision 3). The parked ForgeCAD `web/src` frontend stays
  a seed option.

## Consequences

- Positive: the core product workflow works today on this host; remaining work is
  additive (workspace layer, UI customization) rather than kernel surgery.
- Negative / accepted costs:
  - The fork inherits 21 tracked known-failing kernel corpus cases (loud failures;
    none block the common workflow).
  - Upstream moves extremely fast; the fork must **pin and cherry-pick deliberately**,
    and owns the format migrations its pin implies.
  - Snapshots-not-live cross-reference semantics until PR-2 is built.
  - Drawings and assemblies are below Onshape maturity (PR-11/PR-12 future).
  - Brand licence: SolidCraft name/logo/icon artwork may not be reused outside
    SolidCraft without permission; a public ForgeCAD rebrand requires replacing the
    artwork (M4). Code is MIT OR Apache-2.0.

## Known limitations and unresolved architecture questions

Recorded here so they are not lost; each becomes a future ADR or phase spec:

1. **Workspace architecture is undecided** (M2 design phase): workspace file format
   (new format family vs folder + manifest), workspace-aware command resolution,
   save/open/recovery semantics, navigation UX.
2. **Live cross-design references**: need persistent cross-design topology identity,
   which does not exist (assessment §1.5). Later ADR.
3. **wasm scale**: 77.8 MB gzip startup; synchronous design open on wasm; no
   documented wasm memory-ceiling policy; WebGPU unverified on real hardware in the
   assessment environment.
4. **Persistent-naming residuals**: history naming not yet through sheet-metal/
   plastic/surface/emboss features; a shell of an already-shelled body lacks exact
   face names.
5. **Upstream pin policy details**: cherry-pick cadence, which upstream migrations to
   adopt, how the regression corpus tracks upstream kernel fixes.
6. **Branding/rename timing** and artwork replacement plan.
7. **GitHub ownership transition** (origin/upstream remotes, repo naming collision
   with the archived `I-am-Invictus/ForgeCAD`): recommendations prepared, execution
   pending explicit approval (consolidation session handoff).

## Alternatives considered

- **Continue ForgeCAD (Option A):** rejected — 6+ months with a hard kernel dead-end
  risk; the OCCT fallback is blocked on this host.
- **SolidCraft engine + custom React frontend now (Option C):** rejected as a starting
  bet — ~3–5 person-months to rebuild the UI; kept as a future option via the command
  seam.
- **Force ForgeCAD's document model into SolidCraft's doc crate (Approach B):**
  rejected — invasive rewrite of the working core (decision 5).