# Technical gap analysis — capabilities, defects and risks

**Date:** 2026-12-08 · **Baseline commit:** `643b185a3f`
Status classes: **V** = implemented and verified (runtime test in this assessment or repo test
corpus); **I** = implemented, not verified here (repo docs/tests claim it; this assessment did not
re-run those suites); **P** = partially implemented; **M** = missing; **D** = known defect /
limitation. Evidence paths are given; "runtime" = observed live in the browser app this session.

---

## 1. Capability matrix

| Area | Status | Evidence / notes |
|---|---|---|
| Sketch solver (constructive + Levenberg–Marquardt, rank-DOF, redundancy) | **V** | `crates/sketch` (837 tests); runtime: centered rectangle solved to **dof 0**, status `solved` |
| Sketch constraints/dimensions (25+ geometric, 15+ dimensional) | **V** | `sketch/src/model.rs:369-602`; runtime: dimensioned rectangle fully constrained |
| Feature history, rollback, suppress, reorder, redefine | **V** | `crates/doc/src/eval.rs` (fingerprint-incremental); runtime: edit-earlier recompute exact |
| Persistent topology/naming within a design | **V** (with D below) | history-driven names, `FaceSource`, face anchors; naming corpus 182/185 |
| Persistent naming across designs | **P** | path + fingerprint + body names + payload hashes only; no shared identity space |
| B-rep kernel (solidcore, safe Rust) | **I** (with D) | `solidcore/`; kernel ladder 12/12 tiers pass; corpus 1 279 cases, **21 known failures**; self-described experimental 0.0.x |
| Fillets/chamfers (constant, variable, G2 on straight edges) | **V** | runtime: R5 on 4 vertical edges exact to 1e-11 |
| Shell / draft | **I** (with D) | `solid.shell`, `solid.draft`; shell limits on doubly-shelled bodies; draft on convex planar bodies/walls |
| Booleans | **I** (with D) | exact for prisms/qualified cuts; "coincident curved configurations can still fail"; 4 known-failing cases |
| Holes / threads / patterns / mirror / split / combine | **V** | runtime: hole + circular pattern exact |
| STEP import/export | **V** | runtime: AP242 export 32.9 KB, import lossless to 14 sig digits; assembly structure, names, colours, healing (`docs/step-import.md`) |
| Assemblies: components, occurrences, joints (13 kinds), mates-as-constraints, motion links, dynamics, contact sets | **I** | `crates/doc/src/joints.rs`, `crates/dynamics`; milestone 4/19 pieces; runtime: cross-design insert + update links proven |
| Cross-design assembly references | **P** | `DesignLink` snapshot + explicit update (runtime-proven); **not live**; joints cross-design only via flexible linked occurrences |
| Drawings | **P** | large surface implemented (views, dims, balloons, tables, revisions, HLR, SVG/PNG/PDF/DXF export) but many commands planned; GD&T provisional/non-compliant; HLR limited to analytic surface types; `ROADMAP.md` line "not in the app yet" is stale |
| Mass properties (mass, CoM, inertia tensor) | **I** (with D) | `cmd/mass_properties.rs`; tessellation-based (~1e-4), not exact analytic integration |
| Design persistence (`.sc` container, autosave, recovery, migrations) | **V** | runtime: OPFS save → reload → reopen exact; atomic saves, 5-min autosave, recovery entries, stepwise format migrations |
| Browser runtime (web app, command bridge, OPFS storage, service-worker offline) | **V** | this assessment: full workflow in Chrome 159; `xtask web-api-test`/`web-offline-test` exist in CI |
| WebGPU path | **I** (untestable here) | `navigator.gpu` present but no adapter in headless Chrome on this platform; wgpu falls back to GL |
| WebGL2 fallback | **V** | runtime: `?webgl` and automatic fallback both render and model |
| wasm memory limits | **?U** | no documented ceiling policy found; 219.6 MB raw wasm compiles and runs here |
| Sheet metal | **I** | implemented; extensions 1/30 done |
| Threads (cosmetic + modelled M3–M20) | **I** | `docs/threads.md`, thread catalogue service |
| Plugins (commands/panels/workspaces/themes) | **I** | `docs/plugins.md`; additive only |
| Python API | **P** | bindings built; wheels not yet auto-uploaded (`docs/python-api.md`) |
| MCP server | **I** | out of scope for this product vision |
| CAM / toolpaths | **M** | "There is no CAM in SolidCraft yet" (`ROADMAP.md:50`); `feature-cam` is mechanism cams, not CNC |
| KiCad/PCB import, point clouds, Render workspace, URDF/MJCF/SDF export | **I** | bonus capabilities beyond the vision |

---

## 2. Known defects and limitations (prioritized for the intended application)

### P1 — Architectural gaps against the product vision
1. **No document container / live cross-design references.** The vision (Document > Part Studios >
   Assembly with live edits) needs a workspace layer and, eventually, live references. Today links
   are snapshot + explicit update (see `DOCUMENT_ARCHITECTURE.md`). This is the largest product gap.
2. **Drawings are not a finished product.** GD&T explicitly provisional ("standards compliance
   outstanding"), HLR covers analytic surfaces exactly but samples splines/intersections; many
   commands still planned. If drawings matter early, budget for them.
3. **Assembly maturity is early** (4/19 pieces): no placement rules, fastener stacks and weldment
   corners pending; interference/contact uses bounded tessellation samples, **not exact continuous
   collision detection** ("local thin walls and small details remain limitations",
   `docs/roadmap-detail.md:636-639`).

### P2 — Kernel reliability tail
4. **21 known-failing kernel corpus cases** (`solidcore/crates/solidcore/tests/kernel_cases_known_failing/`):
   13 fillets (mostly G2 corner/continuity), 4 booleans (coincident curved), 4 shells. solidcore
   self-describes as experimental with "deferred paths". For a personal app this is acceptable but
   should be tracked; failures are *loud* (the design refuses bad geometry rather than corrupting).
5. **Persistent-naming residual gaps** (M5): history not yet through sheet metal, plastic, surface
   and emboss features; a shell of an already-shelled body has no exact face names (also blocks
   print faces/lines).

### P3 — Browser/wasm specifics
6. **Startup cost**: 77.8 MB gzip wasm; first paint waits on download + compile (seconds on localhost,
   much worse on slow networks). Opening a design "still rebuilds synchronously" (`docs/perf.md`);
   STEP parallel body prep is serial on wasm; view-DXF export synchronous in browser; GL backends
   clamp AA to 1×.
7. **WebGPU unverified on real hardware** in this assessment; WebGL2 path verified. Manual test
   instructions in `BROWSER_VALIDATION.md` §6.
8. **wasm memory ceiling undocumented** (UNVERIFIED); large assemblies may hit browser limits with
   no in-repo guidance.

### P4 — Documentation staleness (distrust these)
9. `docs/capabilities.md` / `README.md` reference-part counts ("75 of 76") vs `docs/oracle.md`
   (90/90); `ROADMAP.md` drawings status; `docs/kernel-cases.md` coverage table (superseded by the
   solidcore corpus known-failing lists). Verify against code/corpus before quoting.

### Not defects (strengths worth noting)
- Testing culture is exceptional: oracle/reference suite (90 cases), 1 279-case kernel corpus with
  gate-enforced known-failing list, 12-tier kernel ladder with goldens, seeded fuzz rig with volume
  identities, mutation testing, naming/design/drawing corpora, hostile-input fuzz over every
  command, ~49 k `#[test]` across the workspace.
- Persistence durability: atomic saves, autosave, recovery, kill-mid-save tests.
- STEP fidelity: own AP203/214/242 reader/writer, assembly structure, colours, healing; oracle
  round-trips every case through STEP.
- Loud failure philosophy: unresolvable references and bad geometry are reported, never guessed.

---

## 3. Bottom line for the fork decision

SolidCraft already implements and (partly runtime-)verifies the core of the intended application:
real sketch solver with full constraint control, exact parametric feature history with edit-earlier
recompute, correct fillets/holes/patterns, lossless STEP round-trip, durable persistence, a working
browser app with a tested command bridge, and an extensible, gated UI architecture. The gaps that
matter for the vision are **structural** (no document container / live cross-design references),
**maturity-related** (assemblies 4/19, drawings partial, kernel failure tail) and
**browser-scale** (wasm size, synchronous open). None of these are disqualifying for a personal
tool; the document-container gap is the one that requires new engineering (Approach A in
`DOCUMENT_ARCHITECTURE.md`), and the UI gap (ribbon-free chrome) has an accepted in-repo design to
build on.