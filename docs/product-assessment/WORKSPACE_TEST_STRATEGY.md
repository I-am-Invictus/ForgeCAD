# Workspace test strategy — phases 1A–1E

- **Date:** 2026-12-08 · **Baseline commit:** `26ac4f67ea`
- **Companion to:** `WORKSPACE_ARCHITECTURE.md` and `WORKSPACE_IMPLEMENTATION_PLAN.md`.
- **Method rules** (from `docs/development/phases/README.md`, carried over from the archived
  ForgeCAD project and the assessment's verification pattern):
  - **Truth by numbers:** geometry claims checked against analytic values or measured
    references (the assessment's exact-volume assertions are the model).
  - **Errors are features:** failures surface as structured, user-visible errors; hostile input
    is fuzzed, never guessed around.
  - **Headless first:** engine behavior verified headlessly (CLI/command bridge) before UI
    claims.
  - **Regressions are permanent:** every failure found gets a test that stays.
  - **Performance is measured:** every performance claim cites a measurement; a >20% regression
    blocks completion.
  - **Honest status:** every acceptance criterion is PASS / FAIL / NOT TESTED — untested
    functionality is never classified as passing.

---

## 1. Test layers and where each lives

| Layer | What it proves | Where tests live | Existing precedent |
|---|---|---|---|
| Unit (workspace crate) | data model: round-trip, ids, limits, validation | `crates/workspace/src/*_tests.rs` (in-crate `#[cfg(test)]`, the repo's style) | `crates/doc/src/drawing_tests.rs`, `crates/doc/src/ids.rs` tests |
| Unit (io) | `.scwks` container: write/read, detection, atomic save, limits | `crates/io/src/design/` tests | drawing container tests, `crates/io/src/design.rs` tests |
| Format gate | family pending/fold machinery for the new family | `scripts/test-format-pending.sh` (extended), CI `PATH_GATES` (`xtask/src/ci.rs:35-60`) | existing design/drawing family test |
| Engine command tests | every `workspace.*` command: results measured as numbers, contracts, hostile params | `crates/engine/src/schema/workspace.rs` tests + `crates/engine/src/cmd/` tests | `crates/engine/src/schema/component_link_tests.rs`, `where_used` tests |
| Hostile-input fuzz | no panic on any parameter shape | `hostile_params_never_panic` corpus keys (`xtask/src/lists.rs`); `.agents/skills/solidcraft-crash-safety/SKILL.md` | existing corpus over every command |
| UI scenario tests | tree, badges, open/close/save flows | `crates/ui-egui` scenarios (per `.agents/skills/solidcraft-tests/SKILL.md`) | existing UI scenarios |
| Control-channel tests | commands reachable through `engine.execute` (the path the browser bridge and MCP use) | ui-egui control tests | `crates/ui-egui/src/control.rs` tests |
| Browser end-to-end | the real product workflow in Chrome | `window.solidcraft.execute` scripts + manual session (assessment pattern) | `docs/assessment/MECHANICAL_WORKFLOW_TEST.md`, `BROWSER_VALIDATION.md`; `xtask web-api-test`, `web-offline-test` |
| Regression asset | the whole workflow, headlessly, on every change | `scripts/` + `tests/` (M1 item, `docs/product/ROADMAP.md:35-36`) | planned M1 workflow script |
| Performance | open/save/switch times, 20-member workspace | measured scripts, numbers in handoffs | `docs/perf.md`, `xtask perf` |

Gates that must stay green throughout: `cargo xtask ci` (path-selected), `layers`, `lists`,
`i18n`, `ui-containers`, `ui-modules`, `wasm`, `web-offline-test`, `web-api-test`.

---

## 2. Phase 1A tests — data model, format, headless commands

### 2.1 Workspace crate unit tests

- **Round-trip:** `Workspace` with 0, 1 and many members of all three kinds; `None` and
  `Some` paths; unicode names; JSON → struct → JSON equality (modulo layout).
- **Id stability (property-style):** allocate → save → load → allocate more; ids never 0, never
  reused, never collide within a workspace (the `IdSource` collision redraw,
  `crates/doc/src/ids.rs:110-120`, exercised through the workspace API).
- **Limits:** > `MAX_MEMBERS` members refused; name > 256 bytes refused; manifest > 1 MiB
  refused; each with a clear error.
- **Validation/hostile:** duplicate member ids, unknown `MemberKind`, empty name, control
  characters in name/path, path traversal (`../`, absolute paths) in `Member::path` — all
  rejected or sanitized with errors, never panics.

### 2.2 io container tests

- Write → read round-trip byte-stable for the manifest payload.
- Detection: ZIP magic without extension; `container.json` `content: "workspace"` recognized;
  `read_design` on a workspace file → clear refusal; `read_workspace` on a design → clear
  refusal (the drawing-refusal pattern, `crates/io/src/design/drawing.rs:92-114`).
- Atomic save: `.bak` present after replace; simulated write failure leaves the previous file
  intact (exercise `safe_write::write_atomic`, `crates/io/src/safe_write.rs:516-518`).
- Limits: oversized manifest refused by the bounded reader; duplicate/ambiguous entry names
  refused (container reader guarantees, `crates/format/src/container.rs:198-204, 410-413`).

### 2.3 Format family tests

- `FORMAT`-equivalent computes 1 for the new family; writing stamps `solidcraft-workspace/1`.
- A pending change file: written format bumps, `format_pending` lists the change, the file
  reopens, and after `scripts/fold-format-pending.sh` the folded `v2/` step upgrades a v1 file
  (idempotence test per the pending README, `crates/doc/src/format/pending/README.md`).
- `scripts/test-format-pending.sh` extended to the workspace family passes (merge of two
  pending changes, fold creates one `v2/` folder, second fold is a no-op).
- Newer-file tolerance: a file stamped with a future workspace format opens with the
  salvage/warning behavior (or a clear refusal if salvage is not wired for this family yet —
  decide in 1A and record; designs' mechanism is `crates/doc/src/newer_file.rs:1-23`).

### 2.4 Engine command tests (headless first)

For every `workspace.*` command: contract check (bad types → `BadParams`), output schema
present, and behavior measured:

- `workspace.new` → template with fresh id, empty members.
- `workspace.save` → file exists, reopenable, members' paths relative and rebased on
  `save_as` (test the rebase rule against `design_link.rs:177-179` semantics with a fixture
  folder move).
- `workspace.open`/`list` → members with ids/kinds/names/resolved paths; missing member file
  reported, not fatal; empty workspace OK.
- `workspace.add_member`/`remove_member`/`rename_member`/`reorder_member`/`set_active` →
  manifest state verified after each; remove keeps the file on disk; rename touches nothing
  else.
- `workspace.check` → file presence per member; link digest status where a design is readable.
- Hostile: every command's parameters fuzzed through the `hostile_params_never_panic` corpus
  (new ids added to the keys list, `xtask/src/lists.rs`).

**Acceptance mapping:** 1A AC-1…AC-8 map onto §2.1–2.4 plus the gate runs.

---

## 3. Phase 1B tests — UI integration

- **Scenario tests** (ui-egui): create workspace → add members → tree shows kinds/names/order;
  open member → tab appears with the design; switch tabs → session/camera/undo swap correctly
  (the `DocSlot` swap, `crates/ui-egui/src/documents.rs:852-908`); close member with unsaved
  changes → prompt; remove member → confirm → manifest updated.
- **Control-channel tests:** the interception pattern — `document.list`/`activate`/`close`
  still answer per tab; `workspace.*` orchestration commands behave through `engine.execute`
  (the browser bridge path, `apps/solidcraft-web/src/api.rs:61-66`).
- **Start page:** recent `.scwks` entries open the workspace flow; plain designs unaffected
  (regression: existing recent-files tests stay green).
- **Badges:** stale dot and missing-file marker render through `TabBadge`
  (`documents.rs:3685`) — scenario asserts badge state transitions.
- **Browser OPFS:** create/save/reload/reopen across a page reload (handles/prune,
  `apps/solidcraft-web/src/disk.rs:105-136, 541-584`); flat-name collision refused with a
  clear error; Save As to disk keeps member handles.
- **Gate regression:** `ui-containers`, `ui-modules`, `i18n --check`, `lists`, `wasm`,
  `web-offline-test` all green (the new panel kind and locale strings must satisfy them).

**Manual browser test (1B, recorded with screenshots):** create workspace "Test doc"; add
Part Studio 1 (new) and Part Studio 2 (existing file); model the assessment's plate in PS1
(sketch → extrude → fillet → hole → pattern, volumes per `MECHANICAL_WORKFLOW_TEST.md`); save;
reload; reopen; verify tree, tabs, geometry, active-member restore.

---

## 4. Phase 1C tests — stale detection and explicit update

- **Engine-level (headless, the core proof):** design A (box 30×20×10, volume 6000 mm³) saved;
  design B inserts A (`component.insert_design`); A edited to 40×20×10 and saved (8000 mm³);
  B still 6000 (**snapshot semantics asserted**); `component.update_links` on B → 8000
  (**update asserted**). This is the assessment's runtime proof turned into a permanent test.
- **Failure paths:** A deleted → B's link reports the problem, old bodies kept; A edited to
  something that fails to evaluate → per-link `failed` entry, other links unaffected; cycle
  introduced → `LinkCycle` refusal, no partial state.
- **Undo:** each update is one undo step per design; `edit.undo` restores previous geometry
  (volume back to 6000).
- **UI scenarios:** badge appears on stale member, clears after update; "Update references"
  acts only on open dependents; report shows updated/unchanged/failed counts.
- **No-silent-change test:** open a stale dependent, perform unrelated commands, verify
  geometry unchanged until an explicit update (the tab-return auto-refresh is existing
  behavior and folder-scoped — assert it does not act outside allowed folders).

**Manual browser test (1C):** the 1B workflow extended — edit PS1's thickness, save, watch the
badge on PS2/Assembly, run Update references, verify volume 46 385.31 mm³ (the plate's edited
value from `MECHANICAL_WORKFLOW_TEST.md` step 10), undo, verify it returns.

---

## 5. Phase 1D tests — assembly integration

- **Insert from tree (scenario):** Part Studio member → "Insert into assembly" → component +
  occurrence with the source's bodies (volume verified); `component.links` lists the link with
  fingerprint.
- **Structure option:** `structure: true` → `LinkTree` populated (`document.rs:6448-6479`);
  source component tree mirrored; update preserves identities (joint/hidden-placement
  survival per `LinkTree` docs).
- **Joint survival:** a joint on a linked face survives an update (`Feature::link_faces`
  remapping, `document.rs:6068-6072`, `component_link.rs:4785`) — assert joint still resolves
  to the same face after the source changes.
- **Cycle refusal:** assembly → part-studio-it-depends-on insert → `LinkCycle`, no partial
  state (`component_link.rs:4090-4100`).
- **Persistence:** save workspace → close → reopen → assembly shows instances without
  re-insert (`Import` feature embeds geometry, `document.rs:3990-4011`); with the source
  present, update works.
- **Drawing member:** a `.scdwg` member whose source is a sibling member file opens and draws
  it (path resolution, `drawing.rs:314-318`).
- **STEP export of the assembly** (existing `file.export_step`): structure + volumes preserved
  (oracle-style check).

**Manual browser test (1D):** two Part Studios + assembly + drawing in one workspace; STEP
export/re-import; reopen; screenshots.

---

## 6. Phase 1E tests — regression and reliability

- **Round-trip suite:** workspace with members of all kinds → save → close → reopen → manifest,
  members, links, geometry (volumes), per-member undo stacks all verified.
- **Scale:** 20-member workspace — tree lists without evaluating members (assert: no model
  evaluation until a tab opens); tab cycling interactive; save-all time measured.
- **Large member:** a generated large design (many features/bodies) as one member + many small
  members; open/save measured; container limits behavior observed (not exceeded).
- **Corruption suite:** truncated `.scwks`; unknown fields (newer-file tolerance); missing
  member files; duplicate ids; path traversal in paths — each refused or tolerated with a
  clear message, app stays usable (crash-safety rule).
- **Web endurance:** build a small real project; kill the page mid-save; reopen; recovery
  offers unsaved members; finish; quota-exceeded simulated → error reported, no crash.
- **Regression asset:** the headless workflow script (create workspace → model → insert →
  update → save → reopen → verify volumes) runs on every fork change; exits 0 on a clean
  checkout. This closes the M1 planned asset (`docs/product/ROADMAP.md:35-36`).
- **Performance baseline:** workspace open/save/switch times recorded on desktop and web
  before/after each phase; >20% regression blocks completion (phases README).

---

## 7. What is NOT tested here (and why)

- **Live cross-design references:** they do not exist (deferred, ADR-0001); no test may imply
  them. Tests assert snapshot + explicit-update semantics instead (§4).
- **Cross-design joints:** not supported (only flexible linked occurrences, assessment §1.3);
  out of scope.
- **Kernel correctness:** inherited from the foundation's corpus (oracle 90/90, kernel ladder,
  known-failing gate); the workspace layer adds no geometry code, so it adds no kernel tests.
  The 21 tracked known-failing cases stay tracked, not chased (ROADMAP M4).
- **Cloud/collaboration/PDM:** out of product scope (ADR-0001 decision 6).

---

## 8. Evidence and handoff format

Per `docs/development/phases/README.md` and the assessment's pattern, each phase's session
handoff (`docs/development/sessions/SESSION_<date>_<topic>.md`) records:

1. Every AC with PASS / FAIL / NOT TESTED and the evidence (test name, command output,
   measurement, screenshot path).
2. Performance numbers with the measurement method.
3. Known limitations found (honest tracking).
4. The regression asset update, if any.

Screenshots for visible UI changes follow the repo rule (own screenshots,
`.agents/skills/solidcraft-contributing/SKILL.md`); browser manual tests run on this host per
`docs/assessment/BROWSER_VALIDATION.md` (Chrome, `--enable-unsafe-swiftshader` for software
WebGL where needed).