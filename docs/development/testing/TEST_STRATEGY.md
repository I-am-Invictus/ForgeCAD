# ForgeCAD testing strategy

- **Status:** design and assessment only — this document specifies the testing system; it
  does not build it. No production source, no test harness, no fixture and no CI file is
  changed by the task that produced it.
- **Date:** 2026-12-08 · **Baseline commit:** `26ac4f67ea` ("docs: establish ForgeCAD
  product foundation") · **Repository:** `/home/nmc220/code/solidcraft`, branch `main`.
- **Owner:** the ForgeCAD product work on this fork (milestone M2 and beyond,
  `docs/product/ROADMAP.md`).
- **Companions:** `docs/development/phases/README.md` (phase discipline and the retained
  testing methodology), `docs/book/src/dev/testing.md` (the developer harness reference —
  this strategy builds on it, it does not replace it), the three workspace design
  deliverables (`docs/product-assessment/WORKSPACE_{ARCHITECTURE,IMPLEMENTATION_PLAN,TEST_STRATEGY}.md`),
  and the assessment evidence (`docs/assessment/BROWSER_VALIDATION.md`,
  `MECHANICAL_WORKFLOW_TEST.md`).
- **Evidence labels** follow `docs/development/sessions/README.md`: **[verified]** =
  observed directly in this assessment; **[reported]** = taken from an existing record.

---

## 0. How to read this

§1 inventories what the repository can already do (it is more than most projects hope to
build). §2–§6 design the layers, the browser approach, the manual workflow, the fixture
library and the end-to-end acceptance workflows. §7–§9 place tests into the existing CI
and repository conventions and define the phase gates. §10 lists gaps, risks and the
decisions that need a human. §11 is the prioritised roadmap for introducing the
infrastructure this document recommends.

The single most important fact for everything below: **SolidCraft already drives one
control protocol from three places** — the headless UI-scenario harness, the browser's
`window.solidcraft` bridge, and the native control channel / MCP / CLI
(`docs/control-protocol.md`, 123 methods; `crates/ui-egui/src/control.rs::handle` is the
one dispatcher behind all three; `docs/browser-api.md` confirms the browser bridge "uses
the same command ids, parameters, control handlers and undo history as the desktop control
channel"). A workflow written once at the command level is therefore verifiable on all
three surfaces. The strategy leans on that property everywhere.

---

## 1. Current testing infrastructure assessment

Everything below was inspected at `26ac4f67ea` with a dirty working tree containing only
the uncommitted Phase 1A-T1 workspace crate (`crates/workspace/`, 25 passing unit tests,
uncommitted) and the untracked design deliverables. **[verified]**

### 1.1 What already exists

| Capability | State | Where / how it runs |
|---|---|---|
| **Unit + engine tests** | mature | in-crate `#[cfg(test)]` and `*_tests.rs`; `crates/engine/tests/` (211 files: `unit/cmd/` 81, `unit/schema/` 89); results measured as numbers (volume, area, topology counts against derived values) |
| **Hostile-input fuzz** | mature | `hostile_params_never_panic` (`crates/engine/src/tests.rs`): every command × documented parameter × junk values; key list sorted-checked by `cargo xtask lists`; the crash-safety rule (no panic outside tests) |
| **UI scenario harness** | mature, large | `crates/ui-egui/src/scenario.rs` drives a real `SolveApp` headless through the real control dispatcher; **182 JSON scenarios** (`crates/ui-egui/tests/scenarios/`, ~5900 steps), ~40 `expect` assertion kinds, screenshots, crash-restart, autosave, file-picker stubs, AccessKit widget lookup; one `#[test]` codegen'd per file |
| **Layout / raster tests** | exists | `crates/ui-egui/tests/ui_layout.rs`, `window_widths.rs`; a deterministic software rasteriser (`tests/support/raster.rs`) for image comparison |
| **Reference (oracle) tests** | mature | `tests/oracle/` — **91 cases** (`recipe.json` + `expected.json`, 20 with `reference.stl`); replayed by `cargo xtask oracle`; expected values analytic (`tools/oracle-analytic/`) or FreeCAD-generated (`tools/freecad-oracle/`); Hausdorff surface distance; STEP export/re-import per part; results in `docs/oracle.md` |
| **Kernel regression rig** | mature, large | `tests/kernel-cases/` — **1,202 case dirs** across 19 areas + a 12-tier complexity ladder (`golden.json`); one process per case via `solidcraft-cli kernel-cases`; per-area `KNOWN_FAILING`/`PATHS`; `cargo xtask kernel-cases`, `kernel-rig.yml`, `fillet-rig.yml`; new cases go to solidcore's corpus (the root folder only shrinks) |
| **Action matrix** | exists | `tests/action_matrix/` — every ordinary action on every face/edge/vertex/body of a design corpus, ratcheted against `baseline.json`; `costs.json` time/memory budgets; 1-in-40 sample per CI, full matrix nightly |
| **Design-file corpus** | exists | `apps/solidcraft-cli/tests/corpus/` — **12 saved `.solidcraft` designs** from old builds/eras + expected records; rule: *never regenerate with a newer build*; `design_corpus.rs` |
| **Engine `.sc` fixtures** | exists | `crates/engine/src/tests/fixtures/` — 13 era-versioned saved designs; `crates/io/tests/fixtures/mixed-version/` (0.45.0 round-trip), `fixtures/pcb/` |
| **Command-script corpus** | exists | `examples/regressions/` (42), `examples/acceptance/` (5, incl. `sensor_enclosure`, `drawing_m2`), `examples/perf/large-assembly.json`; run by `solidcraft-cli run`, `engine.script`, scenario `{"script": …}` |
| **Browser E2E (headless Chrome + CDP)** | exists, hand-rolled | `xtask/src/web_offline_test.rs` — a minimal DevTools-protocol client over raw WebSocket; `cargo xtask web-api-test [--smoke] --site dist/web` (JS command bridge, real mouse/keyboard, dialogs by published handle, OPFS write-failure injection, DXF/SVG/PNG export, camera persistence across reload) and `cargo xtask web-offline-test` (service-worker offline/update across 22 page launches with simulated offline/flaky/hung networks) |
| **WASM compile gate** | exists | `cargo xtask wasm` = `cargo check --target wasm32-unknown-unknown` over every Layer/Shared crate + `solidcraft-web` + `ui-kit-gallery`. Compile-only — no Rust test runs on the wasm target |
| **Web size budget** | exists | `cargo xtask web-size --site dist/web` against `xtask/web-size-budget.toml` (Pages workflow) |
| **Control channel + MCP** | mature | `crates/control/` (loopback JSON-lines, per-launch token); MCP server `solidcraft-cli mcp` (auto/bridged/headless/HTTP); `docs/control-protocol.md` (123 methods); ~9,500 lines of tests (`crates/mcp/src/tests.rs` 8,404; `mcp-server`, `mcp_connect`, `mcp_http`, `client_tests`) |
| **Browser JS bridge** | exists | `apps/solidcraft-web/src/api.rs` installs `window.solidcraft.{request,execute,commands,inspect,buttons}` — the same control protocol; `docs/browser-api.md` |
| **Perf gates** | exists | `cargo xtask perf` (kernel speed-and-quality gate: fails a case >2× **and** >0.25 s slower, or with worse output quality; `tests/kernel-cases/SLOWDOWNS_ACCEPTED`); `cargo xtask perf-big` (~2,500-body robot, frame stalls >50 ms); `solidcraft-cli bench-open`/`bench-agent`; profiler (`docs/perf.md`) |
| **Format-pending gate** | exists | `scripts/test-format-pending.sh` + `xtask/src/ci.rs` `PATH_GATES`; one new file per design-format change in `crates/doc/src/format/pending/` |
| **Known-failing / quarantine gates** | exists | `tests/KNOWN_FAILING_TESTS` (12 tracked) and `tests/QUARANTINED_TESTS` (flaky, 14-day expiry), sorted-checked by `cargo xtask lists`, graded by `cargo xtask known-failing --junit`; fails on an unlisted failure **and** on a listed test that now passes |
| **Mutation testing** | pilot | `.cargo/mutants.toml` + `docs/mutation-testing.md`: cargo-mutants judged only by the black-box oracle suite; weak spots documented (tessellation, offset/shell/emboss, blends, STEP/IGES) |
| **External corpus** | nightly | `tests/external-corpus.toml` — hash-pinned NIST PMI STEP files, downloaded at test time; `external-corpus.yml` |
| **CI** | extensive | `.github/workflows/ci.yml` (~25 jobs) + 23 more workflows; Blacksmith runners; `cargo xtask fast` (pre-commit) and `cargo xtask ci` (pre-push) as local gates |

### 1.2 Methodology already in force (retained from the archived project + assessment)

From `docs/development/phases/README.md` and the assessment's verification pattern — these
are binding on the ForgeCAD product work and are *not* re-proposed here:

- **Truth by numbers:** geometry claims are checked against analytic values or measured
  references (the assessment's exact-volume assertions are the model; e.g. a fillet volume
  against `4·(1−π/4)·r²·t`).
- **Errors are features:** failures surface as structured, user-visible errors; hostile
  input is fuzzed, never guessed around.
- **Headless first:** engine behaviour is verified headlessly (CLI / command bridge) before
  any UI claim.
- **Regressions are permanent:** a failure found gets a test that stays (in an existing area
  file, never a per-bug file — #3226).
- **Performance is measured:** every performance claim cites a measurement; a >20%
  regression blocks completion.
- **Honest status:** every acceptance criterion is PASS / FAIL / NOT TESTED; untested
  functionality is never classified as passing.

### 1.3 Gaps (honest)

1. **No project-wide testing strategy document existed** until this one. The developer
   harness reference (`docs/book/src/dev/testing.md`) and the workspace-specific
   `WORKSPACE_TEST_STRATEGY.md` exist, but nothing ties the layers, the browser approach,
   the fixture library, the acceptance workflows and the phase gates together for the
   product.
2. **No `e2e` concept or runner.** The repo's word is "scenario"; the headless UI scenarios,
   the browser CDP tests and the command-script corpus are three separate mechanisms with no
   unifying runner or shared script format.
3. **Browser automation has two known defects** (root-caused, *not* fixed in code):
   `Chrome::launch` (`xtask/src/web_offline_test.rs:1708-1721`) passes no software-rendering
   flag, so on a GPU-less host `web-api-test` cannot get a WebGL2 context and times out
   (`docs/assessment/BROWSER_VALIDATION.md` §5); and `find_chrome()` cannot locate
   Playwright's bundled Chromium (only fixed macOS/Windows paths + four `PATH` names), so
   `CHROME=<path>` must be set manually. **[verified]** against the source and the
   assessment.
4. **UI scenarios cannot be replayed in a real browser.** The 182 JSON scenarios are consumed
   only by the Rust `Harness`; the browser tests re-express the same ideas as separate
   hand-written JS strings inside `web_offline_test.rs`. There is no shared script format, so
   a scenario does not automatically become a browser test.
5. **No Rust test executes on the wasm target** (`cargo xtask wasm` is `cargo check` only;
   no `wasm-bindgen-test`). Browser behaviour is verified only by driving the compiled web
   build in headless Chrome.
6. **No visual/pixel regression gate for the browser build.** `ui.screenshot` is used in the
   smoke test only to assert frames *change*; the native side has the rasteriser for image
   comparison, the browser side has no golden-image gate.
7. **No Firefox / Safari / Edge coverage** anywhere (Firefox explicitly "not testable" in the
   validation record).
8. **The M1 regression workflow asset is still planned, not built** (`docs/product/ROADMAP.md`
   M1; `docs/development/phases/README.md` "regression workflow asset"). Its specification is
   `docs/assessment/MECHANICAL_WORKFLOW_TEST.md`.
9. **No workspace/product-level fixtures exist yet.** `crates/workspace/` has only `src/`
   (unit tests inside); there are no `.scwks` fixtures, no workspace recipe corpus, no
   multi-Part-Studio test designs. (Expected — the workspace layer is at 1A-T1.)
10. **Fixture naming is fragmented:** root `tests/`, `examples/regressions/`, four per-crate
    `tests/fixtures/`, `solidcore/fixtures/`. There is no single `regression/` or `testdata/`
    directory (the ROADMAP's M1 item proposes one).
11. **Oracle coverage gaps** (documented in `docs/oracle.md`): boss, lip/groove, snap-fit,
    rest and plastic rules have no reference case (engine tests only); case 95's corrected
    analytic COM reference awaits a replay; case 60 has no `reference.stl`.
12. **Mutation-testing weak spots** (documented): tessellation/display mesh, offset/shell/
    emboss/lip, blends, STEP/IGES exchange — candidates for new oracle/engine fixtures.

---

## 2. Recommended testing architecture

### 2.1 The layer model

The strategy keeps the repository's existing layers and names them explicitly. Each layer
has one job, one home, and one runner; nothing is duplicated.

| Layer | Proves | Lives in | Runner | When it runs |
|---|---|---|---|---|
| **A. Unit** | a crate's logic in isolation: data model, validation, ids, serialisation, error handling, malformed input | in-crate `#[cfg(test)]` / `*_tests.rs` (the repo convention) | `cargo test -p <crate>`; `cargo xtask fast`/`ci` | every commit; local |
| **B. Engine/command** | every command's contract, output schema and measured behaviour; cross-crate document lifecycle | `crates/engine/src/schema/` + `crates/engine/tests/unit/`; `apps/solidcraft-cli/tests/` | `cargo xtask test`; nextest in CI | every commit |
| **C. Headless UI scenario** | the real app driven by real input through the real control dispatcher: panels, dialogs, tabs, badges, camera, save/reopen, crash recovery | `crates/ui-egui/tests/scenarios/*.json` | `cargo test -p solidcraft-ui-egui --test scenarios`; `cargo xtask test -- scenarios` | every commit (PR lane excludes heavy ones) |
| **D. Reference / oracle** | geometry correctness against analytic or FreeCAD truth; STEP round-trip | `tests/oracle/` | `cargo xtask oracle` | merge queue / main / nightly |
| **E. Kernel rig** | kernel operation correctness + speed/quality at scale | `tests/kernel-cases/`, solidcore corpus | `cargo xtask kernel-cases`, `cargo xtask perf` | kernel-path PRs, nightly |
| **F. Browser E2E** | the shipped wasm build as a real browser app: JS bridge, OPFS persistence, offline/update, real input | `xtask/src/web_offline_test.rs` (`web-api-test`, `web-offline-test`) | `CHROME=… cargo xtask web-api-test --site dist/web` | merge queue (smoke), main/Pages (full) |
| **G. Manual acceptance** | a human using the app as a CAD user would; the only layer that judges feel, not just correctness | session handoff + screenshots; `docs/assessment/` pattern | human, per §4 | each phase; before release |
| **H. Performance / endurance** | scale, memory, long sessions, repeated save/load; no unexplained >20% regression | `cargo xtask perf`/`perf-big`, `bench-open`/`bench-agent`, measured scripts | dedicated jobs, nightly | phase completion; nightly |

### 2.2 The through-line: one protocol, three drivers

Because the headless harness, the browser bridge and the CLI/MCP all dispatch through
`crates/ui-egui/src/control.rs::handle`, the recommended architecture is **command-level
first**:

1. Express a workflow as control-channel commands (`engine.execute`, `document.inspect`,
   `ui.at` + `ui.click`, `ui.key`, …) with numeric assertions (volumes, counts, dof, errors).
2. Prove it headlessly first (scenario harness or `solidcraft-cli run script.json`) — the
   "headless first" rule.
3. Re-prove it in the browser through `window.solidcraft.request(...)` — the same protocol —
   for the surfaces that only exist there (OPFS, service worker, real input).
4. Lock it in as a permanent regression asset (§5) once it passes.

This keeps the three drivers honest against each other: a command that behaves differently in
the browser than headless is a defect the architecture is designed to surface, not hide.

### 2.3 What is deliberately *not* proposed

- **No new test framework or dependency.** The repo's harnesses (libtest + nextest, the
  scenario JSON language, the CDP client, the oracle/kernel-rig runners) are kept. Adding
  Playwright/Puppeteer/Selenium is explicitly rejected (§3).
- **No restructuring of existing test directories.** New product fixtures get a new home
  (§8); existing corpora stay where they are.
- **No re-testing of kernel correctness at the product layer.** The workspace layer adds no
  geometry code; kernel truth is inherited from the oracle/kernel-rig corpora. Product tests
  assert *workflow* and *persistence* semantics, measured as numbers.

---

## 3. Browser automation recommendation

### 3.1 Decision: extend the existing hand-rolled CDP harness; do not adopt Playwright

**Recommendation:** keep `xtask/src/web_offline_test.rs` as the browser automation tool and
extend it. Do **not** introduce Playwright, Puppeteer, Selenium or a JS/TS test project.

**Rationale** (each point is a reason the existing tool wins for *this* repository):

1. **It already exists, works, and is wired into CI.** `web-api-test` and `web-offline-test`
   run in the `wasm` job (merge queue/nightly) and the `pages` workflow (main). A new tool
   would have to be built *and* wired *and* maintained before it proved anything.
2. **Zero new dependencies.** The task and the repo's ground rules disfavour unnecessary
   dependencies; the CDP client is hand-rolled precisely to avoid them. Playwright would add
   a Node toolchain, a browser download and a package graph to a Rust-first repo.
3. **The control protocol makes a browser-automation library redundant.** Playwright's value
   is driving a page through a browser; here the app *is* the automation surface —
   `window.solidcraft.request(method, params)` speaks the same 123-method protocol as the
   headless harness and MCP. Assertions are numeric (`document.inspect` volumes, `ui.inspect`
   camera), not DOM-poking, so a DOM-automation library buys little.
4. **The existing client already covers the hard cases:** real `Input.dispatchMouseEvent` /
   `dispatchKeyEvent`, dialogs clicked by published handle (`ui.at {handle: "dialog:…"}`),
   OPFS `createWritable` failure injection, deterministic offline/flaky/hung network
   simulation across 22 launches, DXF/SVG/PNG export, camera persistence across reloads.

**Cost of the decision (the two defects in §1.3.3, both small, both needing approval because
they touch `xtask`):**

- Add a software-rendering fallback (`--enable-unsafe-swiftshader`) to `Chrome::launch` so the
  harness reaches a WebGL2 context on GPU-less hosts. Root-caused in `BROWSER_VALIDATION.md`
  §5: adding the flag to the identical launch made the same build reach ready in 5.9 s.
  On CI runners (lavapipe/GPU) it is unnecessary; it must be a *fallback*, not unconditional,
  to avoid changing the GPU path.
- Make `find_chrome()` also consult Playwright's browser cache (`~/.cache/ms-playwright/…`)
  or document `CHROME=<path>` as the supported override (it already works). This host has
  `chromium-1255` installed but `find_chrome()` cannot see it. **[verified]**

### 3.2 What the browser layer must test (the product surface only exists here)

- Create / open / save / reopen a **workspace** (`.scwks`) in OPFS across a page reload;
  flat-name collision refused with a clear error; Save As to disk keeps member handles.
- Multiple Part Studios open as tabs; switching swaps session/camera/undo; missing member
  reported, not fatal.
- The `MECHANICAL_WORKFLOW_TEST.md` plate workflow through the bridge with analytic volume
  checks (the regression-asset model, §5).
- Offline / update / service-worker behaviour with workspace files (already 22 launches).
- Browser memory growth and WASM behaviour over a long session (§2.5, endurance).

### 3.3 The scenario↔browser gap — recommended approach

The 182 headless scenarios and the browser JS tests are two dialects of the same protocol.
Two options, in priority order:

- **Short term (recommended now):** keep the existing pattern — browser workflows are
  hand-written JS test strings inside `web_offline_test.rs` (`SMOKE_TEST`, `API_TEST`,
  `DRAWING_TEST`, …), extending it with a `WORKSPACE_TEST`. This is proven, CI-wired and
  needs no new machinery.
- **Medium term (a decision, §10):** if the divergence becomes a maintenance burden, build a
  small **scenario→CDP replay runner** that feeds the existing JSON scenario steps to the
  browser build through `window.solidcraft.request` (the step vocabulary already maps:
  `start`→`ui.start`, `click`→`ui.at`+`ui.click`, `key`→`ui.key`, `expect`→`ui.inspect`/
  `document.inspect`). This would unify layers C and F. **Not recommended before the
  workspace layer is proven**, because the replay runner is itself a piece of test
  infrastructure that must be tested.

### 3.4 Cross-browser (future, explicitly out of scope now)

Firefox/Safari/Edge are not covered and cannot be headless-tested on this host (WebGPU could
not initialise headless here; `BROWSER_VALIDATION.md` §3.6). Cross-browser is a separate
future decision; the CDP harness is Chrome-only by design. Record it as a known limitation,
not a gap to close now.

---

## 4. Manual acceptance testing procedure

A repeatable workflow a human runs to test ForgeCAD as a normal CAD user. It is useful
**today**, before any browser automation is extended, and after every phase.

### 4.1 Start the application

**Native desktop (fastest loop):**

```sh
cargo run --release -p solidcraft -- --sample        # built-in sample plate
# or open a fixture design:
cargo run --release -p solidcraft -- path/to/design.sc
# headless-control variant (drives the same UI without a window):
Xvfb :99 & DISPLAY=:99 cargo run --release -p solidcraft -- --control 7878
```

**Web (the shipped surface):**

```sh
cd apps/solidcraft-web && trunk serve                # dev, 127.0.0.1:8781
# or the release build the CI/tests use:
cd apps/solidcraft-web && trunk build --release --public-url ./   # -> ../../dist/web
# serve dist/web with any static server, then open it in Chrome
```

Method and host notes: `docs/assessment/BROWSER_VALIDATION.md` §1/§6 (trunk v0.21.14;
headless Chrome needs `--enable-unsafe-swiftshader` for software WebGL here; WebGPU needs a
desktop GPU browser). **[reported]**

### 4.2 Load test fixtures

- Open a saved design: native `solidcraft <file>.sc`; web File→Open (OPFS or disk handle).
- Open the built-in sample: `--sample` (native) / `?sample` (web URL flag).
- Run a command script headlessly for a deterministic check:
  `solidcraft-cli run examples/acceptance/sensor_enclosure.json --out part.step`.
- Workspace fixtures (once 1A-T3 exists): open a `.scwks` from the start page's recent list.

### 4.3 Perform the standard workflows

Use the five acceptance workflows (§6) as the manual script. The default manual session is
**Workflow 1** (existing CAD regression) plus, once the workspace layer exists, **Workflow 2**
(multiple Part Studios). Drive modelling either by clicking the ribbon or through the control
channel (`window.solidcraft.execute(...)` in the browser; `solidcraft-cli mcp` /
`examples/demo/enclosure_ui_mcp.py` natively) — both are legitimate; record which was used.

### 4.4 Identify expected results

Expected results are **numbers**, not impressions:

- Geometry: analytic volumes/areas (the `MECHANICAL_WORKFLOW_TEST.md` plate is the worked
  model — extrude 32 000 mm³, fillet 31 828.31853…, hole 31 602.12385…, pattern
  30 923.53984…, thickness-12 recompute 46 385.30976… mm³, all to ~1e-11). **[reported]**
- Sketch: `dof 0`, status `solved`, expected profile count.
- History: `document.inspect {timeline:true}` lists the expected features with no errors/warnings.
- Persistence: reopen → same volumes, same feature list, same camera, per-member undo intact.
- A step is PASS only if the measured number matches the expected value within the stated
  tolerance; otherwise FAIL (never "close enough").

### 4.5 Report failures and reproduce bugs

Follow the repository's existing problem-report model (`docs/problem-reports.md`):

- In-app **Report a problem** attaches the model (`.sc`), screenshot, log, system info and
  failed-operation details; an agent files via `diagnostics.report_issue {...}`.
- **Reproduction is a script + the design:** the attached `.sc` holds the whole history, so a
  failure replays on the same build (`system.commit`) with the failed command:
  ```sh
  echo '{"commands":[{"command":"solid.fillet","params":{…}}]}' > replay.json
  solidcraft-cli run replay.json --in design.sc
  ```
- For a manual finding, write the session handoff (`docs/development/sessions/`) with the
  exact steps, the expected vs measured numbers, the fixture used, and the commit
  (`system.commit`); record it as FAIL with evidence, never as "probably fine".

### 4.6 Cadence

Run the manual workflow at the end of every phase (the phase-completion protocol in
`docs/development/phases/README.md`), before every release, and whenever a behaviour change
cannot be expressed as a number. Screenshots for visible UI/model changes follow the repo
rule (own screenshots; `.agents/skills/solidcraft-contributing/SKILL.md`).

---

## 5. Canonical regression asset library

### 5.1 Principles

- **Fixtures are version-controlled** where practical; three classes, matching the repo's
  existing convention:
  1. *Generated then checked in* (oracle `expected.json`/`reference.stl`, ladder
     `golden.json`, sample thumbnails) — regenerated by a recorded command, never hand-edited.
  2. *Hand-authored, must never be regenerated* (the design corpus's era-versioned
     `.solidcraft`/`.sc` files — "the point is that it was written by the old one").
  3. *Fetched at test time, never committed* (external corpus, hash-pinned).
- **Do not modify existing regression assets to create fixtures** (task scope rule, and the
  repo's own rule: regressions live in existing area files, #3226).
- **Generate the large ones in tests**, do not commit big binaries (the 1E plan's rule).
- **Numeric expectations only**, derived analytically or from a recorded reference.

### 5.2 Fixture catalog

The catalog below maps the task's required fixture types onto what already exists and what
the workspace layer must add. "Layer" = which test layer(s) use it (A unit, C scenario,
D oracle, F browser, H perf).

| # | Fixture | Purpose | Features exercised | Expected result | Verified by | Layers | Status |
|---|---|---|---|---|---|---|---|
| 1 | Simple sketch | solver/constraint baseline | sketch, dimension, constrain | `dof 0`, solved, 1 profile | scenario `s01…`; oracle `01-box` | A,C,D | **exists** |
| 2 | Extruded block | solid creation | `solid.extrude` | volume 32 000 mm³ (plate) / exact | oracle `01-box`; scenario `s01` | A,C,D | **exists** |
| 3 | Revolved part | revolve | `solid.revolve` | analytic volume | scenario `s02_revolve`; oracle cases | A,C,D | **exists** |
| 4 | Multi-feature mechanical component | the product's core workflow | sketch→extrude→fillet→hole→pattern→param edit | the `MECHANICAL_WORKFLOW_TEST.md` volume series | `examples/acceptance/`; scenario `s01`,`s13` | C,D,F | **exists** (script); **formalise as the regression asset** (§5.3) |
| 5 | Multi-body Part Studio | several bodies in one design | union/cut, bodies | body count + per-body volumes | engine tests; oracle | A,B,D | **exists** (engine fixtures, oracle) |
| 6 | Complex feature history | timeline rebuild, persistent refs | many features, edit-early | rebuild without errors; refs survive | scenario `s06_edit_early_feature`; oracle | C,D | **exists** |
| 7 | Multiple independent Part Studios | the workspace data model + tabs | `workspace.*`, member isolation | members open/save independently; ids stable | **new** workspace recipe + scenario | B,C | **to create** (1A/1B) |
| 8 | Assembly with inserted components | `component.insert_design` | insert, occurrence, `LinkTree` | instance volumes; structure mirrored | scenario `s07_components_joint_drive`; `tests/fixtures/w23-assembly-sheet` | B,C | **exists** (design-level); workspace-level **to create** (1D) |
| 9 | DesignLink dependencies | cross-design reference | `component.links`, fingerprint | link recorded; snapshot semantics | engine tests (`component_link`) | B | **exists** (design-level) |
| 10 | Stale references | staleness + explicit update | edit source → dependent stale → `update_links` | 6000→8000 mm³ pattern; update applied | **new** workspace recipe | B,C | **to create** (1C) |
| 11 | Malformed / corrupted files | crash-safety, refusal | truncated `.scwks`, unknown fields, bad ids | clear error, app usable, no panic | `hostile_params_never_panic`; `kill_mid_save`; io mixed-version | A,B | **pattern exists**; workspace cases **to create** (1A/1E) |
| 12 | Large-scale stress workspace | scale, lazy open, endurance | 20+ members, large member | tree lists without evaluating; save-all measured | **new** generated fixture | C,H | **to create** (1E) |

**Net-new fixtures the workspace layer must add** (7, 10, 12, and the workspace cases of 11)
are designed in §5.4; they do **not** replace or modify any existing asset.

### 5.3 The regression workflow asset (closes M1)

The single most valuable new asset is the **headless regression workflow** the ROADMAP (M1)
and phases README have planned: a CLI-runnable script exercising
*sketch → extrude → cut → fillet → pattern → parameter edit → recompute → STEP → re-import*,
run on every fork change, exiting 0 on a clean checkout. Its specification is
`docs/assessment/MECHANICAL_WORKFLOW_TEST.md`; its model runner is `solidcraft-cli run
examples/acceptance/*.json`. Recommended home: `examples/acceptance/` (it already holds the
acceptance scripts) **or** a new `regression/` directory if the M1 item's `regression/ + run
script` shape is preferred — **a decision (§10)**, because the ROADMAP names `regression/`.
For the workspace layer, extend the same asset to *create workspace → model → insert → update
→ save → reopen → verify volumes* (the 1E regression asset).

### 5.4 Workspace fixture design (to create in 1A/1B/1C/1E — design only here)

Proposed home **`tests/workspace/`** (a new directory under the existing root `tests/`,
following the `tests/oracle/`, `tests/action_matrix/` convention; no restructuring):

- `tests/workspace/recipes/*.json` — command-script recipes (the repo's standard headless
  format: `{"description":…, "commands":[…]}`) for `workspace.new/add_member/save/open/
  list/check/update_references`, each with numeric expectations.
- `tests/workspace/manifests/*.scwks` — hand-authored, era-versioned workspace containers
  (class 2: never regenerate with a newer build), including one minimal, one full (all three
  member kinds), and corrupted variants (truncated, unknown field, duplicate id, traversal
  path) for the refusal tests.
- `tests/workspace/expected/*.json` — the measured expectations (volumes, member counts, id
  stability), analytic where possible.
- Generated large fixtures (the 20-member stress workspace, a large member) are **produced by
  a test/script**, not committed (class 3-style; the 1E plan's rule).

Each fixture declares purpose, features, expected result and verification in a small
`README.md` beside it (the `tests/oracle/README.md` and `tests/fixtures/*/README.md`
pattern), so the catalog stays self-documenting.

---

## 6. End-to-end acceptance workflows

Five prioritised workflows. "Now" = testable on the current tree; "1A/1B/…" = depends on
that phase. Each names its layers, fixtures and the numeric expectation that makes it pass.

### Workflow 1 — Existing CAD regression  *(NOW; formalise as the M1 asset)*

Open an existing SolidCraft design → create sketches and features → save and reopen →
confirm geometry and feature history are preserved.

- **Layers:** B (engine), C (scenario), D (oracle), F (browser, optional).
- **Fixtures:** `examples/acceptance/sensor_enclosure.json`, the `MECHANICAL_WORKFLOW_TEST.md`
  plate, oracle `01-box…`, design corpus.
- **Pass:** volumes match the analytic series; `document.inspect {timeline:true}` shows the
  expected features, no errors; reopen reproduces them; STEP round-trip preserves volume to
  ~14 significant digits.
- **Status:** the machinery exists (scenarios `s01`/`s13`, oracle, `kill_mid_save`); the work
  is to **lock the plate workflow in as a permanent headless regression asset** (§5.3).

### Workflow 2 — Multiple Part Studios  *(1A headless; 1B UI; 1E browser)*

Create a workspace → create multiple Part Studios → model different components independently
→ switch between them → save and reopen the workspace.

- **Layers:** A (workspace crate), B (`workspace.*` commands), C (UI scenario: tree/tabs),
  F (browser: OPFS reload).
- **Fixtures:** `tests/workspace/recipes/` (new), manifest fixtures, one new UI scenario.
- **Pass:** members carry stable, non-zero, unique ids across save/load; each Part Studio
  opens/saves independently (independent undo/camera/autosave per `DocSlot`); reopen lists all
  members with correct kinds/names; active member restores; volumes per member match.

### Workflow 3 — Cross-Part-Studio references  *(1C)*

Insert/reference geometry from another Part Studio → modify the source → detect stale
references → explicitly update → verify dependent geometry.

- **Layers:** B (engine: the core proof), C (badge scenario).
- **Fixtures:** two-design recipe (A box 30×20×10 = 6000 mm³; B inserts A), the edited-A
  variant (40×20×10 = 8000 mm³).
- **Pass:** after editing+saving A, B still reads 6000 (**snapshot asserted**); `update_links`
  on B → 8000 (**update asserted**); deleted/failing source → clear per-link error, old bodies
  kept, no crash; one undo step per design; **no silent geometry change** without user action.
  This is the assessment's runtime proof turned into a permanent test.

### Workflow 4 — Assembly  *(1D)*

Insert multiple components → verify references and transforms → test supported propagation.

- **Layers:** B, C, F.
- **Fixtures:** assembly recipe inserting ≥2 Part Studios; `tests/fixtures/w23-assembly-sheet`.
- **Pass:** inserted component + occurrence appear with the source's bodies (volume verified);
  `component.links` lists the link with fingerprint; `structure: true` mirrors the source tree
  (`LinkTree`); joints on linked faces survive an update; cycle insertion → `LinkCycle`, no
  partial state; save→close→reopen shows instances without re-insert.
- **Note:** cross-design joints do **not** exist (only flexible linked occurrences); no test
  may imply live cross-design mating (ADR-0001; architecture §2.9).

### Workflow 5 — Persistence and recovery  *(partial NOW at design level; workspace in 1A/1E)*

Repeated save/load → Save As → missing member files → corrupt workspace manifests →
interrupted or failed writes.

- **Layers:** A, B, C, F (browser endurance), H.
- **Fixtures:** corrupted `.scwks` variants (new), `kill_mid_save` pattern, io atomic-save
  tests, OPFS write-failure injection (exists in `web-api-test`).
- **Pass:** atomic save leaves a `.bak`; an interrupted write leaves the previous file intact;
  a missing member is reported, not fatal; a corrupt manifest is refused with a clear message
  and the app stays usable; repeated save/load is byte-stable for the manifest payload; the
  browser survives a reload and a mid-save kill, offering recovery of unsaved members.

### Now-vs-future summary

| Workflow | Testable now | Depends on |
|---|---|---|
| 1 — Existing CAD regression | **yes** (formalise the asset) | — |
| 2 — Multiple Part Studios | headless data model only (1A-T1 done) | 1A commands, 1B UI, 1E browser |
| 3 — Cross-PS references | no | 1A, 1B, 1C |
| 4 — Assembly | design-level pieces exist | 1A–1D (workspace integration) |
| 5 — Persistence/recovery | design-level (atomic save, kill_mid_save) | 1A-T3 (io), 1E (workspace/endurance) |

---

## 7. CI and developer workflow design

### 7.1 The existing pipeline (kept)

| Stage | Command | What it runs |
|---|---|---|
| **Local dev loop** | `cargo xtask fast` | fmt + cheap repo checks (assets, lists, skills, layers, ui-containers, ui-modules, mesh-decisions, shared) + full-workspace clippy + tests of *affected packages* (nextest `local-ci`, heavy excluded) + solidcore suite when `solidcore/` changed |
| **Pre-commit** | `cargo xtask fast` | (same — the documented pre-commit gate; `pixi.toml [tasks.fast]`) |
| **Pre-push** | `cargo xtask ci` | the `fast` core + every path-gated check (i18n, kernel-cases coverage, plugin-examples, format-pending) + wasm check + doc tests + Chrome offline test (skipped without Chrome); mirrors CI's path filters |
| **GitHub Actions — PR** | `ci.yml` | Select checks → Format/repo checks → Quick compile → Clippy → tests of dependents → web-offline-test (non-blocking). Heavy tests, action-matrix sample, oracle, wasm-smoke are **excluded** from the PR lane |
| **GitHub Actions — merge queue / main** | `ci.yml` + `kernel-rig.yml` | adds wasm build + `web-api-test --smoke`, doc tests, heavy tests, action-matrix sample, oracle, kernel rig (path-selected) |
| **GitHub Actions — main (Pages)** | `pages.yml` | full `web-api-test --site dist/web` + `web-offline-test` + `web-size` budget |
| **Nightly** | schedules | action-matrix (full), property tests, external corpus, generated files, nightly alerts |
| **Pre-release** | `release-gate.yml` | `ci.yml --cross-compile` + `kernel-rig.yml` + release dry run; all must pass |

### 7.2 What runs where (the rule)

- **Fast feedback (every commit / PR):** unit (A), engine/command (B), headless UI scenario
  (C), fmt/clippy/lint gates, wasm *compile* check. These are the `fast`/PR lane.
- **Before a phase is complete:** the full `cargo xtask ci --all` for touched paths **plus**
  the phase gate's specific suites (§9): oracle, the new workspace fixtures, the browser
  smoke, and a recorded performance baseline.
- **Before committing:** `cargo xtask fast` (the documented gate).
- **In GitHub Actions:** PR lane as today; merge queue/main adds browser smoke + heavy; Pages
  adds full browser E2E; nightly adds endurance/perf.
- **Before a release:** `release-gate.yml` + the full regression asset (§5.3) + the browser
  E2E + a performance baseline comparison.

### 7.3 Where the workspace/product tests slot in (no new CI machinery)

| New test | Rides on |
|---|---|
| `crates/workspace` unit tests (A) | the existing `tests` job (nextest, workspace scope) — automatic |
| `workspace.*` engine command tests (B) | the existing `tests` job + `hostile_params_never_panic` corpus (new ids added to the keys list, `xtask lists`-checked) |
| format-family pending gate | extend `xtask/src/ci.rs` `PATH_GATES` + `scripts/test-format-pending.sh` for `crates/workspace/src/format/**` (the 1A plan's item 4) |
| workspace UI scenarios (C) | the existing `scenarios` test binary — automatic (one `#[test]` per JSON file) |
| workspace fixtures / regression asset (§5) | a new `cargo xtask` subcommand **or** a `solidcraft-cli run` script invoked by the existing CLI/oracle jobs; keep it in the merge-queue/main lane, not the PR fast lane |
| browser workspace E2E (F) | extend `web-api-test` with a `WORKSPACE_TEST`; runs in the `wasm` job (smoke) and Pages (full) as today |
| workspace perf baseline (H) | a measured script; numbers recorded in the phase handoff; >20% regression blocks completion (phases README rule) |

**Keep expensive suites separate:** browser E2E, oracle, kernel rig, action matrix, perf-big
and the external corpus stay off the PR fast lane (they already are); the workspace
regression asset and browser suite join the merge-queue/main/nightly lanes, never the
per-commit loop.

---

## 8. Proposed repository organisation

Respect the existing layout; add only what is new. No directory is moved or renamed.

```text
crates/<crate>/src/*_tests.rs        A. unit (in-crate, the repo convention)
crates/engine/src/schema/            B. command contracts + output schemas
crates/engine/tests/unit/            B. engine command/integration tests
apps/solidcraft-cli/tests/           B. CLI integration (corpus, action_matrix, mcp_*, kill_mid_save)
crates/ui-egui/tests/scenarios/      C. headless UI scenarios (JSON; one #[test] each)
crates/ui-egui/tests/                C. layout/raster/support
tests/oracle/                        D. reference tests (recipe.json + expected.json [+ reference.stl])
tests/kernel-cases/                  E. kernel rig (+ ladder); new kernel cases → solidcore corpus
tests/action_matrix/                 E. action matrix baseline + costs
xtask/src/web_offline_test.rs        F. browser E2E (web-api-test, web-offline-test)
apps/solidcraft-web/                 F. the wasm app under test (no JS test project — see §3)
examples/acceptance/                 command-script acceptance fixtures (+ the regression asset, §5.3)
examples/regressions/                command-script regression seeds
apps/solidcraft-cli/tests/corpus/    era-versioned design corpus (never regenerate)
crates/engine/src/tests/fixtures/    era-versioned .sc engine fixtures
tests/workspace/                     NEW: workspace recipes + manifests + expected + README (§5.4)
tests/KNOWN_FAILING_TESTS             honest known-failure gate (sorted, xtask lists-checked)
tests/QUARANTINED_TESTS               flaky-test quarantine (14-day expiry)
docs/development/testing/            NEW: this strategy (+ future sibling test docs)
docs/development/phases/              phase specs (per-phase acceptance criteria)
docs/development/sessions/            session handoffs (evidence, PASS/FAIL/NOT TESTED)
docs/assessment/                      assessment evidence (BROWSER_VALIDATION, MECHANICAL_WORKFLOW_TEST)
docs/book/src/dev/testing.md          the developer harness reference (kept; link to this strategy)
```

Principles: unit tests stay in-crate; integration tests stay in the crate's `tests/` or the
CLI's; product-level workspace fixtures get one new home (`tests/workspace/`); browser
automation stays in `xtask` (no JS project); documentation stays in `docs/development/`
(strategy/phases/sessions) and `docs/assessment/` (evidence). The fragmentation noted in
§1.3.10 is **not** fixed by restructuring — `tests/workspace/` follows the existing
`tests/<corpus>/` convention rather than forcing a merger.

---

## 9. Phase-specific test gates

Every phase ends green with **objective, verifiable** completion criteria (the phases README
protocol: stop → run all verification → evaluate every AC PASS/FAIL/NOT TESTED → update
status docs → write the handoff → commit → stop). The ACs themselves are defined in
`WORKSPACE_IMPLEMENTATION_PLAN.md`; the gate below is *which suites must be green and which
evidence must be recorded* for each phase. Headless-before-UI and regressions-are-permanent
apply throughout.

### Phase 1A — Workspace data model, file format, headless commands

**Gate:** `cargo test -p solidcraft-workspace` green; `crates/io` workspace container tests
green (round-trip, detection, atomic save + `.bak`, limits); engine `workspace.*` command
tests green (contracts, output schemas, measured behaviour); `hostile_params_never_panic`
includes the new ids and passes; format-family pending gate (`scripts/test-format-pending.sh`
extended) passes; `cargo xtask layers`, `lists`, `wasm` green.
**ACs:** 1A AC-1…AC-8 (round-trip exact; `.scwks` detection + mutual refusal; atomic save;
list/open report missing member not fatal; hostile refused; format machinery; gates; id
stability). **Evidence:** session handoff with each AC PASS/FAIL/NOT TESTED + the test names
and command output. *Manual:* none required (headless); optionally one `window.solidcraft.
execute` bridge check recorded.

### Phase 1B — Workspace UI and document lifecycle

**Gate:** ui-egui scenario tests for the tree/open/save flow green; control-channel tests for
`workspace.*` through `engine.execute` green; `cargo xtask ci` green for touched paths
(ui-containers, ui-modules, i18n, lists, wasm, web-offline-test); **no regression** to plain
design workflows (start page, recent designs, `doc.open`, tabs).
**ACs:** 1B AC-1…AC-8 (create/add 3 Part Studios/save/reopen; tabs independent; rename
manifest-only; remove prompts/keeps file; missing member + corrupt manifest handled; browser
OPFS reload; gates; no plain-design regression). **Evidence:** handoff + **manual browser
test** (Workflow 2) with screenshots.

### Phase 1C — Reference staleness and explicit updates

**Gate:** the engine two-design insert/edit/update test green with the **6000→8000 mm³**
numeric proof; failure paths (deleted source, failing source, cycle) green; ui-egui badge
scenario green; no-silent-change test green.
**ACs:** 1C AC-1…AC-6 (stale badge + update with numeric volume; deleted source; failing
source per-link; one undo step per design; no automatic change; `cargo xtask ci` green).
**Evidence:** handoff + manual browser test (Workflow 3) with screenshots.

### Phase 1D — Assembly insertion and propagation

**Gate:** engine insert/structure/update/joint-survival tests green (volume + joint state
numbers); cycle-refusal test green; ui-egui tree-insert scenario green; STEP export of the
assembly preserves structure + volumes (oracle-style).
**ACs:** 1D AC-1…AC-6 (insert from tree with volume; structure mirror + joint survival; cycle
refusal; edit→update refresh; save/close/reopen without re-insert; `cargo xtask ci` green).
**Evidence:** handoff + manual browser test (Workflow 4) with screenshots; assembly maturity
expectations set honestly (4/19 pieces, TECHNICAL_GAP_ANALYSIS P1.3).

### Phase 1E — Persistence, scale, corruption, endurance, regression

**Gate:** full round-trip suite green; 20-member workspace opens **without evaluating members**
(measured); web survives reload + mid-save kill + quota (report, no crash); **the regression
asset (§5.3) runs headlessly and exits 0 on a clean checkout**; performance numbers recorded
with **no >20% regression** vs the 1B baseline; `cargo xtask ci --all`, `wasm`,
`web-offline-test`, `web-api-test` green.
**ACs:** 1E AC-1…AC-6. **Evidence:** handoff + browser endurance session (Workflow 5) with
screenshots + recorded perf numbers (method cited).

**Cross-phase:** known-failing lists are untouched or honestly updated (never mark untested as
passing); each phase is independently revertible; deferred items (live references,
document-level undo, member duplication, workspace backups, OPFS subdirectories) are recorded
in the handoffs, not forgotten.

---

## 10. Known gaps, risks, and unresolved decisions

### 10.1 Gaps (carried from §1.3, prioritised)

1. No project-wide strategy doc (this document closes it).
2. Browser harness defects: missing `--enable-unsafe-swiftshader` fallback; `find_chrome()`
   blind to Playwright's Chromium (§3.1).
3. No unified e2e runner / shared scenario↔browser format (§3.3).
4. No wasm-target test execution; no browser visual-regression gate; no cross-browser.
5. M1 regression asset planned, not built (§5.3).
6. No workspace/product fixtures yet (§5.4) — expected at 1A-T1.
7. Fixture naming fragmented (not fixed by restructuring).
8. Oracle coverage gaps + case-95 replay pending; mutation-testing weak spots.

### 10.2 Risks

- **Upstream churn:** `documents.rs`/`home.rs`/`control.rs` are shared, actively-changed
  files; the workspace work must stay additive and own its pin (ROADMAP "Ongoing").
- **Browser automation host dependence:** the CDP harness needs a Chrome binary and (on this
  GPU-less host) the swiftshader fallback; CI runners differ. Keep `CHROME` overridable and
  treat browser failures as environment-aware (the harness already simulates network faults
  deterministically).
- **Scenario↔browser divergence** is a standing maintenance cost until §3.3 is decided.
- **Performance claims** must cite machine + build + run count (the `docs/perf.md` discipline);
  never compare Linux and Windows timings as a speedup.
- **Test infrastructure is itself code:** the replay runner (§3.3) and any new xtask
  subcommand need their own tests; do not let the harness become an untested surface.

### 10.3 Decisions requiring developer approval

| # | Decision | Recommendation | Why it needs approval |
|---|---|---|---|
| D1 | Browser tool: extend the CDP harness vs adopt Playwright | **Extend the CDP harness** (§3.1) | Avoids a new dependency/toolchain; but it forgoes Playwright's ecosystem — a deliberate trade |
| D2 | Fix `Chrome::launch` (swiftshader fallback) + `find_chrome()` | **Yes, as small additive `xtask` changes** | Touches `xtask` (tooling); must stay a fallback, not change the GPU path |
| D3 | Regression-asset home: `examples/acceptance/` vs a new `regression/` | **New `regression/`** (the ROADMAP M1 names it) | Creates a new top-level directory |
| D4 | Workspace fixture home: `tests/workspace/` | **Yes** (§5.4) | New directory (additive, follows convention) |
| D5 | Scenario→CDP replay runner (unify C and F) | **Defer** until the workspace layer is proven (§3.3) | It is new test infrastructure that must itself be tested |
| D6 | Strategy doc location: `docs/development/testing/TEST_STRATEGY.md` | **Yes** (new subdirectory under `development/`, consistent with `phases/`/`sessions/`) | Creates a new docs subdirectory (additive; nothing moved) |
| D7 | Cross-browser (Firefox/Safari) coverage | **Out of scope now**; record as a limitation | Cannot be headless-tested on this host; a future decision |
| D8 | Commit the 1A-T1 workspace crate + this strategy | **Separate, explicit commits** | The task rules forbid committing here |

---

## 11. Prioritised implementation roadmap

This roadmap introduces the testing infrastructure **over time**; it is not built by the task
that produced this document. Ordered by value and dependency, not schedule.

### P0 — Close the honest gaps that unblock everything (small, no new machinery)

1. **Fix the browser harness** (D2): swiftshader fallback in `Chrome::launch`; teach
   `find_chrome()` about Playwright's cache / document `CHROME`. *Unblocks* running
   `web-api-test` on GPU-less hosts. (~small; `xtask` only.)
2. **Build the M1 regression workflow asset** (§5.3): the headless
   sketch→extrude→cut→fillet→pattern→edit→recompute→STEP→re-import script, exiting 0 on a
   clean checkout, wired into the merge-queue/main lane. *Unblocks* Workflow 1 and the
   "regressions are permanent" rule for the product workflow. (Home per D3.)
3. **Create `tests/workspace/`** (D4) with the recipe/manifest/expected/README skeleton and
   the first fixtures as 1A-T3/T4 land. *Unblocks* the workspace regression corpus.

### P1 — Prove the workspace layer end to end (with phases 1A–1C)

4. **Workspace unit + command tests** (1A): `crates/workspace` (done at 1A-T1), `crates/io`
   container tests, engine `workspace.*` schema tests, hostile corpus ids, format-pending
   gate extension.
5. **Workspace UI scenarios + control-channel tests** (1B): tree/open/save flow, tab
   independence, badges; `workspace.*` through `engine.execute`.
6. **Staleness proof** (1C): the two-design 6000→8000 mm³ insert/edit/update test + failure
   paths + no-silent-change test.
7. **Browser workspace smoke** (§3.2): extend `web-api-test` with a `WORKSPACE_TEST`
   (create/save/reopen a workspace in OPFS across a reload).

### P2 — Scale, reliability and the unified vision (1D–1E and after)

8. **Assembly integration tests** (1D): insert/structure/joint-survival/cycle/STEP-export.
9. **Persistence, corruption and endurance** (1E): round-trip suite, 20-member lazy-open
   measurement, corrupted-`.scwks` refusal, web mid-save/quota endurance, recorded perf
   baseline (no >20% regression).
10. **Decide the scenario↔browser replay runner** (D5): only if the divergence has become a
    real maintenance cost; build it with its own tests.
11. **Close oracle/mutation gaps** as encountered (boss/lip/snap-fit reference cases; the
    documented mutation weak spots) — driven by actual product use, not proactively.
12. **Cross-browser** (D7): a separate future decision, with the evidence it would need.

### Expected cost and complexity

- **P0** is small and mostly mechanical: two `xtask` fixes (D2) and one script asset (§5.3).
  No new dependencies; low risk; high value (it makes the browser layer runnable everywhere
  and locks in the product workflow).
- **P1** is proportional to the workspace phases themselves (the tests are part of each
  phase's acceptance criteria, not extra work); the new artifacts are the `tests/workspace/`
  corpus and one browser smoke test. Moderate; the harnesses already exist.
- **P2** carries the most uncertainty: endurance and perf need measured baselines (method
  discipline per `docs/perf.md`), and the replay runner (D5) is genuinely new test
  infrastructure. Defer it; do not build it speculatively.
- **Total new tooling:** deliberately near-zero. The strategy's thesis is that the existing
  harnesses (scenario JSON, CDP client, oracle/kernel-rig runners, nextest, the known-failing
  gate) are sufficient; the work is **fixing two defects, adding a fixture corpus, and
  locking in workflows** — not building a new test system.

---

## Appendix A — Exact commands cited

```sh
# local gates
cargo xtask fast                 # pre-commit: fmt + cheap checks + clippy + affected tests
cargo xtask ci                   # pre-push: fast core + path gates + wasm + doc tests + chrome
cargo xtask test -- scenarios    # headless UI scenarios
cargo test -p solidcraft-workspace

# reference / kernel
cargo xtask oracle               # tests/oracle/ → docs/oracle.md
cargo xtask kernel-cases --area <area>
cargo xtask perf                 # kernel speed-and-quality gate
cargo xtask perf-big             # ~2500-body robot, frame stalls

# browser (the shipped wasm surface)
cd apps/solidcraft-web && trunk build --release --public-url ./   # -> ../../dist/web
CHROME=<path> cargo xtask web-api-test --smoke --site dist/web
CHROME=<path> cargo xtask web-api-test --site dist/web
cargo xtask web-offline-test --site dist/web
cargo xtask web-size --site dist/web
cargo xtask wasm                 # wasm32 compile check

# CLI / scripts / regression
solidcraft-cli run examples/acceptance/sensor_enclosure.json --out part.step
solidcraft-cli run regression.json --in design.sc      # replay a reported failure
solidcraft-cli mcp --connect 127.0.0.1:7878
solidcraft-cli bench-open design.sc
```

## Appendix B — What this strategy does NOT do

- It does not implement Phase 1A-T2 or any phase.
- It does not modify production source, the workspace crate, CAD behaviour, or any existing
  regression asset.
- It does not introduce dependencies, create fixtures, or commit anything.
- It does not relocate existing documentation (`docs/development/testing/` is a new, additive
  home; nothing moves).
- It does not build the test harness — that is the roadmap in §11, for later tasks.