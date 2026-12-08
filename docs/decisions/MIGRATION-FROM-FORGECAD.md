# Migration record — ForgeCAD → SolidCraft foundation

- **Date:** 2026-12-08
- **Status:** Record of the consolidation that makes this repository the canonical
  ForgeCAD development repository.
- **Sources:**
  - Original ForgeCAD repository: `/home/nmc220/code/ForgeCAD`, branch `main` @
    `a19a95b67c1197763d17396db9e98bf5a353267a`, remote
    `git@github.com:I-am-Invictus/ForgeCAD.git` (kept intact as an archived reference;
    it was not modified during this migration).
  - SolidCraft repository (this one): branch `main` @
    `643b185a3f785f4c4a860adfb9b38850d3d722bc`, remote
    `git@github.com:tangency-labs/solidcraft.git`.
  - Decision evidence: ForgeCAD `docs/SOLIDCRAFT_COMPARISON.md` (2026-12-07, 566 lines)
    and `docs/EXECUTIVE_SUMMARY.md`; this repository's `docs/assessment/` (2026-12-08,
    baseline `643b185a3f`).

## 1. What was retained

Retained as **design references, methodology, and decisions** — not as code:

| Retained item | Original source (ForgeCAD @ `a19a95b`) | Where it lives now |
|---|---|---|
| Onshape-shaped document model: `Document → Part Studios → bodies`, one shared ordered feature history per Part Studio, stable IDs, Part-Studio independence | `docs/architecture/DOCUMENT_MODEL.md`, `crates/forge-doc/src/document.rs`, `AGENTS.md` §3.5–3.7 | Target model in `docs/product/PRODUCT_REQUIREMENTS.md`; bridged by ADR-0001 decision 5 |
| Geometry-is-derived-state principle (never persist geometry; rebuild from feature history) | `docs/decisions/ADR-0004-document-persistence-format.md`, `docs/architecture/DOCUMENT_MODEL.md` §3 | Requirement in `docs/product/PRODUCT_REQUIREMENTS.md`; already SolidCraft practice |
| Versioned persistence with explicit migrations, atomic saves, structured errors, never silent corruption | ADR-0004; `crates/forge-doc/src/persistence.rs` | Requirement in `docs/product/PRODUCT_REQUIREMENTS.md`; SolidCraft `.sc` container already implements it |
| Real-kernel mandate: B-rep topology, exact surfaces, real booleans; no mesh-only hacks; renderers never compute geometry | `AGENTS.md` §3.3–3.4, §3.9–3.10 | Vision principles in `docs/product/PRODUCT_VISION.md` |
| Correctness over UI completeness ("a correct ugly box beats a beautiful fake one") | `AGENTS.md` §3.10 | Vision principles in `docs/product/PRODUCT_VISION.md` |
| Governance discipline: ADRs, session handoffs, phase protocol, honest known-limitations tracking, evidence labeling ([re-verified] vs [reported]) | `AGENTS.md`, `docs/decisions/ADR-0001`, `docs/development/SESSION_PROTOCOL.md`, `sessions/` | `docs/development/phases/README.md`, `docs/development/sessions/README.md` |
| Testing methodology: truth by numbers, errors are features, headless first, regressions permanent, performance measured; analytic verification constants; volume-band assertions for blends | `docs/testing/TEST_STRATEGY.md`, `TESTING.md`, Phase 0/1 handoffs | `docs/development/phases/README.md` (methodology section) |
| Performance-budget discipline (>20% regression blocks completion; every claim cites a measurement) | `docs/architecture/PERFORMANCE.md` | `docs/development/phases/README.md` (methodology section) |
| React/Three.js frontend seed: viewport controls (SolidWorks-like bindings), typed WASM bridge pattern, Playwright E2E harness with React-settle fix | `web/src/`, `web/e2e/app.spec.ts`, Phase 1 handoff fixes | Parked in the ForgeCAD archive as the seed for a future custom-frontend option (see §5) |
| Environment knowledge: Node 20 for web tooling, SwiftShader software-rendering caveat, wasm-bindgen version pinning, headless-browser recipes | `docs/development/DEVELOPMENT_SETUP.md`, ADR-0005, Phase 0 handoff | Referenced by `docs/assessment/BROWSER_VALIDATION.md`; recorded in the session handoff |
| The decision itself: the full comparison and executive summary | `docs/SOLIDCRAFT_COMPARISON.md`, `docs/EXECUTIVE_SUMMARY.md` | Distilled into `docs/architecture/ADR/ADR-0001-solidcraft-foundation.md`; originals remain in the archive |

## 2. What was abandoned

| Abandoned item | Original source | Why |
|---|---|---|
| truck geometry kernel and its adapter | `crates/forge-kernel`, `crates/forge-kernel-truck`, ADR-0003 | Dead end for the product: no fillet/chamfer/shell/draft, no STEP, no mass properties; coplanar booleans fail and coincident solids panic (KL-005/006). The documented OCCT fallback cannot build to `wasm32-unknown-unknown` on this arm64 host (KL-007, four verified failure chains) |
| `forge-sketch` solver | `crates/forge-sketch` | SolidCraft's `crates/sketch` is strictly stronger (splines/ellipses/conics/text/3D, constructive seeding, redundancy detection, 832+ tests). Porting would import a weaker solver for no gain |
| `forge-features`, `forge-doc` implementations | `crates/forge-features`, `crates/forge-doc` | SolidCraft's engine and doc crate are far more capable and tested; only the document-model *design* is retained (as reference) |
| `forge-wasm` bridge and `.fcad` format | `crates/forge-wasm`, ADR-0004 | SolidCraft's wasm build, browser API, and `.sc` container replace them |
| React/Three.js web app as the shipping UI | `web/` | Parked as a future option, not the current path (ADR-0001 decision 6) |
| Phases 0–8 plan and its status records | `ROADMAP.md`, `docs/phases/`, `PROJECT_STATUS.md` | Superseded by the SolidCraft-based roadmap in `docs/product/ROADMAP.md` |
| ForgeCAD ADRs 0002–0006 | `docs/decisions/` | Superseded or absorbed: 0002 (kernel deferral) moot; 0003 (truck) superseded by ADR-0001 here; 0004/0005/0006 concepts absorbed into requirements and methodology, implementations abandoned |

## 3. Why SolidCraft was selected

The five decisive facts (full evidence in ForgeCAD `docs/SOLIDCRAFT_COMPARISON.md`
§1 and `docs/EXECUTIVE_SUMMARY.md`; runtime re-validation in `docs/assessment/`):

1. **ForgeCAD's kernel could not reach the product goal.** truck lacks fillets,
   chamfers, shells, draft, mass properties and STEP; it fails coplanar booleans and
   panics on coincident solids — exactly the configurations sketch-driven modeling
   produces constantly. The OCCT fallback is unbuildable to wasm on this host.
2. **SolidCraft's engine works, proven live on this host.** The assessment
   (`docs/assessment/MECHANICAL_WORKFLOW_TEST.md`) ran a full workflow in the browser
   app — constrained sketch → extrude → R5 fillets → through-hole → circular pattern →
   parameter edit with downstream recompute → STEP export → re-import — with geometry
   exact against analytic values (STEP round-trip matched to 14 significant digits).
3. **SolidCraft walked ForgeCAD's exact path and got past the blocker.** Its own first
   commits used truck; it replaced truck with solidcore (vendored NVIDIA SMLib port,
   Apache-2.0, safe Rust) within weeks, and now carries ~5.0M LOC Rust, ~49k tests, a
   custom STEP stack, and a CI-enforced browser/WASM build.
4. **The one real mismatch — the document model — is bridgeable.** One SolidCraft
   design per Part Studio plus a workspace layer reproduces the Onshape-shaped
   workflow without touching the 293k-LOC doc crate; cross-design insert/update is
   runtime-verified (`docs/assessment/DOCUMENT_ARCHITECTURE.md` §1.4, Approach A).
5. **SolidCraft's weaknesses are real but bounded.** 21–22 tracked known-failing
   kernel edge cases (loud failures, none block the common workflow), a fast-moving
   upstream (mitigated by pinning), drawings/sheet-metal early, egui UI (customizable
   by design), and a separate brand license on name/logo artwork (fine for a private
   fork; replace artwork if rebranding publicly).

Effort comparison (ForgeCAD comparison §13): continuing ForgeCAD ≈ 6+ months with a
kernel dead-end risk; forking SolidCraft ≈ 4–8 person-weeks to an Onshape-style
personal workflow; custom React frontend ≈ 3–5 person-months, kept as a later option.

## 4. Which ForgeCAD concepts remain relevant

- **Document → Part Studios → bodies** as the user-facing model, with **one shared
  ordered history per Part Studio** and **multiple independent Part Studios per
  document** (initially bridged by one design per Part Studio — ADR-0001 decision 5).
- **Bodies do not implicitly reference each other**; relationships are created only by
  features.
- **Stable, never-reused identifiers**; features reference objects by ID, never index.
- **Geometry is derived state**: persisted documents contain features and parameters,
  never geometry; the timeline rebuilds everything.
- **Versioned file formats with explicit migration chains**, atomic saves, structured
  errors, and round-trip guarantees (`load(save(x)) ≡ x`).
- **A genuine CAD kernel mandate** and the engine/UI boundary: the engine compiles and
  tests headlessly; the UI holds no model truth.
- **Governance**: repository as source of truth, ADRs, handoffs, phase protocol,
  honest limitation tracking, and evidence labeling.
- **Testing and performance methodology** as listed in §1.

## 5. Which original implementations must not be ported

- **No ForgeCAD code enters this repository.** Specifically: the truck adapter
  (`forge-kernel-truck`), the kernel facade (`forge-kernel`), the sketch solver
  (`forge-sketch`), the feature evaluator (`forge-features`), the document model
  implementation (`forge-doc`), the WASM bridge (`forge-wasm`), and the `.fcad` format.
  SolidCraft's equivalents are strictly stronger; porting would import the kernel
  ceiling ForgeCAD is escaping.
- **Do not split SolidCraft's document timelines** into per-Part-Studio histories
  (Approach B in `docs/assessment/DOCUMENT_ARCHITECTURE.md`). It is a high-risk rewrite
  of the working core; revisit only with evidence that the Approach A bridge is
  insufficient.
- **Do not replace or wrap the kernel seam** (`kernel-api`/`kernel`/`kernel-solidcore`).
- **Do not "fix" the tracked known-failing kernel tests as a first task**; they are
  accepted upstream limitations, tracked with issues.
- **Do not build the React frontend before the engine workflow is proven** in the
  existing UI. The parked `web/src` stays a seed option, enabled by the command
  registry, never a starting bet.
- **Do not chase upstream daily.** Pin, cherry-pick deliberately, and own the format
  migrations your pin implies (ADR-0001, Consequences).

## 6. Document disposition (full inventory)

ForgeCAD documents reviewed during this migration (all paths relative to
`/home/nmc220/code/ForgeCAD` @ `a19a95b`):

| Document | Disposition |
|---|---|
| `docs/SOLIDCRAFT_COMPARISON.md` | Retained in archive; distilled into ADR-0001 and this record |
| `docs/EXECUTIVE_SUMMARY.md` | Retained in archive; distilled into ADR-0001 and this record |
| `AGENTS.md` | Governance discipline retained (methodology); identity rules superseded by `docs/product/` |
| `docs/architecture/DOCUMENT_MODEL.md` | Retained in archive; design reference for the workspace layer |
| `docs/architecture/FEATURE_ENGINE.md`, `GEOMETRY_KERNEL.md`, `SKETCH_SOLVER.md`, `SYSTEM_OVERVIEW.md`, `PERFORMANCE.md` | Retained in archive; historical design intent only — superseded by SolidCraft's own `docs/architecture.md`, `docs/layers.md`, and the assessment |
| `docs/decisions/ADR-0001` (governed workflow) | Methodology retained → `docs/development/` READMEs |
| `docs/decisions/ADR-0002` (kernel deferral) | Abandoned (moot) |
| `docs/decisions/ADR-0003` (truck kernel) | Superseded by ADR-0001 here; kept in archive as the dead-end evidence |
| `docs/decisions/ADR-0004` (persistence) | Concepts absorbed into `docs/product/PRODUCT_REQUIREMENTS.md`; format abandoned |
| `docs/decisions/ADR-0005` (Playwright E2E) | Methodology retained for the parked frontend option |
| `docs/decisions/ADR-0006` (sketch solver) | Superseded by SolidCraft's solver; semantics lessons kept in archive |
| `docs/phases/PHASE_0..8.md` | Abandoned as plan; per-phase AC discipline retained as methodology |
| `docs/development/SESSION_PROTOCOL.md`, `DEVELOPMENT_SETUP.md` | Methodology retained → `docs/development/`; environment notes superseded by this host's SolidCraft toolchain (`rust-toolchain.toml` pins 1.99.1) |
| `docs/testing/TEST_STRATEGY.md`, `TESTING.md` | Methodology retained → `docs/development/phases/README.md` |
| `docs/handoffs/README.md`, `sessions/README.md`, `sessions/*.md` | Handoff discipline retained → `docs/development/sessions/`; the four 2026-12-07 handoffs stay in the archive |
| `ROADMAP.md`, `PROJECT_STATUS.md`, `CHANGELOG.md`, `KNOWN_LIMITATIONS.md`, `ARCHITECTURE.md`, `README.md`, `ENGINEERING_STANDARDS.md` | Stay in archive as historical records; KL-005/006/007 cited as kernel dead-end evidence |
| `crates/`, `web/`, `scripts/` | Stay in archive; `web/src` parked as future frontend seed |

The assessment deliverables (`docs/assessment/` in this repository) were produced in
this repository on 2026-12-08 against baseline `643b185a3f` and were moved here from
their working location `docs/product-assessment/` without content changes (verified by
SHA-256 before/after comparison).