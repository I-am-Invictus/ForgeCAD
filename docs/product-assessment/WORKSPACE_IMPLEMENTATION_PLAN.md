# Workspace implementation plan — phases 1A–1E

- **Date:** 2026-12-08 · **Baseline commit:** `26ac4f67ea`
- **Companion to:** `WORKSPACE_ARCHITECTURE.md` (the architecture this plan implements) and
  `WORKSPACE_TEST_STRATEGY.md` (how each phase is verified).
- **Discipline:** `docs/development/phases/README.md` — one phase at a time; every acceptance
  criterion (AC) evaluated PASS / FAIL / NOT TESTED with evidence in a session handoff
  (`docs/development/sessions/`); headless before UI claims; regressions are permanent.
- **Roadmap:** milestone M2, `docs/product/ROADMAP.md:38-54`. This plan is the "phase spec"
  M2 asks for ("one ADR + one phase spec"); the ADR follow-up should record the decisions in
  `WORKSPACE_ARCHITECTURE.md` §3–§5 (manifest format, member identity, snapshot semantics).

Phase order is dependency order. Each phase ends green (`cargo xtask ci` for the paths it
touches) and independently testable; no phase requires the next to be useful.

---

## Phase 1A — Workspace data model, file format, headless commands

**Goal:** a `.scwks` workspace file can be created, saved, opened, listed and validated
headlessly (CLI/control channel/MCP and engine tests), with zero UI.

### Scope

1. New crate `crates/workspace` (package `solidcraft-workspace`), layer L2:
   - `Workspace`, `Member`, `MemberKind`, `Metadata` (small bounded map mirroring
     `solidcraft_doc::Metadata`'s shape, `crates/doc/src/metadata.rs:164-167`).
   - Id allocation through `solidcraft_geom::ids::IdSource` (`crates/doc/src/ids.rs:83-130`
     re-exports it; the workspace crate depends on `solidcraft-geom` directly).
   - Limits: `MAX_MEMBERS = 1000`, name ≤ 256 bytes, manifest ≤ 1 MiB
     (mirroring `crates/doc/src/drawing.rs:122-132`).
   - Validation on deserialize: duplicate ids, kind/path sanity, control characters —
     hostile input yields errors, never panics.
   - Format family `solidcraft-workspace/1`: `WORKSPACE: Family<'static>` const,
     `crates/workspace/src/format.rs` + `src/format/pending/README.md`, `build.rs` reusing
     `solidcraft_format::build::lists` (pattern: `crates/doc/build.rs:13-29`,
     `crates/format/src/build.rs:31-77`). First folded version will be `v2/`.
   - serde round-trip; pretty layout consistent with `json_layout` conventions.
2. `crates/io` additions (all additive):
   - `WORKSPACE_EXT = "scwks"` beside `DRAWING_EXT` (`crates/io/src/lib.rs:383`).
   - `FormatSpec` row in the registry (`crates/io/src/formats.rs:279-295`), `Role::Design` for
     v1 (architecture §3.4).
   - `read_workspace`/`write_workspace` beside `write_drawing_container`
     (`crates/io/src/design/drawing.rs:75-82`): ZIP with `workspace.json` +
     `container.json {"format": "solidcraft-container/1", "content": "workspace"}`; atomic
     write with `.bak` (`crates/io/src/safe_write.rs:516-518`).
   - Detection: extend `container_kind`/`file_kind` (`design/drawing.rs:47-72`) with
     `"workspace"`; `FileKind::Workspace`; `read_design` refuses workspace files with a clear
     message (the drawing-refusal pattern, `design.rs:1253-1255`).
3. `crates/engine` additions:
   - `crates/engine/src/cmd/workspace.rs` + `COMMANDS`, registered in
     `gather_command_specs()` (`crates/engine/src/cmd/mod.rs:772-923`).
   - Commands (architecture §7): `workspace.new` (template result), `workspace.open`
     (read + validate + stat members), `workspace.save`, `workspace.save_as` (rebase member
     paths using the `design_link.rs:177-179` rule), `workspace.list`, `workspace.check`
     (file presence +, for designs the engine can read headlessly, link digest status via the
     `component_link.rs:342-362` logic), `workspace.add_member`/`remove_member`/`rename_member`/
     `reorder_member`/`set_active` operating on a manifest file (headless form: by `path`).
   - Input contracts + output schemas in `crates/engine/src/schema/workspace.rs`
     (`checked!`, `.contract`, `.output`; the `schema/unconverted.txt` rule).
   - Re-export `solidcraft_engine::workspace` beside `doc`/`io` re-exports.
4. Gate and registry work:
   - `xtask/src/layers.rs`: `("workspace", Class::Layer(2))` beside `doc` (`:97`).
   - `xtask/src/ci.rs` `PATH_GATES` (`:35-60`) + `scripts/test-format-pending.sh`: add
     `crates/workspace/src/format/**` so the new family's pending files get merge/fold testing.
   - Root `Cargo.toml` needs no change (`members = ["crates/*", …]`, `Cargo.toml:3`).
5. Locale: `cmd.workspace.*` labels via pending catalogs (`cargo xtask i18n --add-missing`);
   help text for any ribbon-shown command later (1B).

**Dependencies:** none (first phase). Uses only existing machinery.

**Files/crates likely to change:** new `crates/workspace/*`; `crates/io/src/lib.rs`,
`crates/io/src/formats.rs`, new `crates/io/src/design/workspace.rs`,
`crates/io/src/design/drawing.rs` (detection branch); new
`crates/engine/src/cmd/workspace.rs`, new `crates/engine/src/schema/workspace.rs`,
`crates/engine/src/cmd/mod.rs` (registration), `crates/engine/src/lib.rs` (re-export);
`xtask/src/layers.rs`, `xtask/src/ci.rs`, `scripts/test-format-pending.sh`; pending locale
files. **Not touched:** `crates/doc`, kernel, eval, `crates/ui-egui`, apps.

**Acceptance criteria (all must be PASS with evidence):**

- AC-1: `Workspace`/`Member` serde round-trip is exact (JSON → struct → JSON byte-equal
  modulo layout), including all `MemberKind`s and `None` paths.
- AC-2: `.scwks` written by `write_workspace` opens with `read_workspace`; detection by ZIP
  magic works without the extension; `container.json` content discriminator is `"workspace"`;
  a design reader refuses a workspace file with a clear error, and vice versa.
- AC-3: atomic save leaves a `.bak`; an interrupted write (simulated) leaves the previous file
  intact (the existing `safe_write` guarantee, tested through the workspace writer).
- AC-4: `workspace.list`/`workspace.open` on a saved file return members with ids, kinds,
  names, resolved paths; a missing member file is reported, not fatal.
- AC-5: hostile parameters to every `workspace.*` command (wrong types, huge counts, control
  chars, duplicate ids, path traversal in member paths) return `BadParams`/errors; the
  `hostile_params_never_panic` corpus includes the new ids and passes.
- AC-6: format family machinery works: `FORMAT`-equivalent computes 1; a pending change file
  bumps the written format and lists itself in `format_pending`; `scripts/test-format-pending.sh`
  passes with the workspace family included; a v1 file opens after a simulated v2 fold.
- AC-7: `cargo xtask layers`, `cargo xtask lists`, `cargo xtask wasm` pass.
- AC-8: member ids are stable across save/load and never 0 or reused within a workspace
  (property test over add/remove sequences).

**Automated tests:** unit tests in `crates/workspace` (round-trip, ids, limits, validation);
`crates/io` tests (container round-trip, detection, atomic save, limits); engine schema tests
for every command (per `crates/engine/src/schema/` convention, measuring results as numbers
where applicable); hostile-input corpus; format-pending script test.

**Manual tests:** none required (headless phase); optionally drive `workspace.new`/`save`/
`open` through `window.solidcraft.execute` in the browser build to prove the bridge carries the
commands (one-line check, recorded in the handoff).

**Risks:** format-family bootstrap in a new crate's `build.rs` (mitigation: copy
`crates/doc/build.rs` shape exactly; the generator is already `pub`); `Role::Design` reuse
making workspaces appear in design-only affordances (accepted for v1, noted in architecture
§3.4); OPFS path validation for member paths must reject `/` escapes on web (test in 1E).

---

## Phase 1B — Workspace integration (UI)

**Goal:** a user creates, opens, navigates and saves a workspace in the desktop and browser UI;
members open as tabs; the existing interface is otherwise unchanged.

### Scope

1. `crates/ui-egui` additions:
   - `workspace.rs` module: `OpenWorkspace` state (manifest, file path, dirty flag, missing
     members, active member id) held on `SolveApp` beside `docs: Documents`
     (`crates/ui-egui/src/lib.rs:937` area). **No engine state changes** — the window
     orchestrates, following the `document.list`/`activate`/`close` interception pattern
     (`crates/engine/src/cmd/documents.rs:1-4`, window side in `control.rs:2589-2609`).
   - Open flow: start-page recent entries for `.scwks` (`home.rs:15, 57, 143-154, 686-696`);
     `doc.open` on a workspace path intercepted by the window; member stat checks off-thread
     (the `home.rs:89-91, 698-731` pattern).
   - Workspace tree panel: new `Product` kind (`panel_runtime/production.rs:24-38`) drawing
     Workspace → Part Studios / Assemblies / Drawings with open/closed/stale state; context
     actions (open, rename, remove, set active) wired to `workspace.*` commands and the
     existing tab machinery (`documents::open_tab_at` `:2570-2619`, `switch` `:852-908`,
     `close` `:3151+`). Must pass `cargo xtask ui-containers` and `ui-modules` gates.
   - Tab badges: stale dot + missing-file marker through the existing `TabBadge` mechanism
     (`documents.rs:3685`, `crates/ui-kit/src/app_bar.rs`).
   - Member lifecycle in the tree: add (new design via `file.new` in a tab, or existing file),
     rename (manifest-only, architecture §4.4), remove (confirm; close tab; keep file),
     reorder; all immediate writes with the manifest save folded in (dirty flag on the
     workspace, saved by `workspace.save` or on close prompt).
   - Save/open semantics in the window: `workspace.save` ensures member files are saved
     (reuse the `file.save_all` "every open design tab that has unsaved changes" answer,
     `crates/engine/src/cmd/file.rs:200-210`); close-prompt integration with `docs.closing`
     (`documents.rs:280`).
2. Browser specifics:
   - Member files are flat OPFS siblings (architecture §5.4); `design_save_route` already
     rejects nested OPFS names (`apps/solidcraft-web/src/disk.rs:48-56`) — the workspace save
     flow must derive flat member names (workspace stem + member name + kind extension) and
     refuse collisions with a clear error.
   - File System Access (`/disk/`) handles: members opened from disk keep their handles like
     designs (`disk.rs:1-8, 59-67`); the manifest itself is just another design-like file for
     picking purposes (1A's `Role::Design` registry row makes `opens_design` true for `.scwks`,
     `disk.rs:161-163`).
3. Localization: new UI strings in `assets/locales/pending/<slug>.json` (tree labels, badges,
     prompts), sorted (`cargo xtask lists`); UK English; terminology per
     `.agents/skills/solidcraft-ui-text/SKILL.md`.

**Dependencies:** 1A (commands + format).

**Files/crates likely to change:** `crates/ui-egui/src/workspace.rs` (new),
`crates/ui-egui/src/lib.rs` (state), `crates/ui-egui/src/documents.rs` (badge hooks),
`crates/ui-egui/src/home.rs` (recent entries), `crates/ui-egui/src/control.rs`
(interception), `crates/ui-egui/src/panel_runtime/production.rs` (panel kind),
`crates/ui-egui/src/context_menu.rs` (entries), `crates/ui-kit` (only if a badge variant is
needed — prefer reusing `TabBadge`), pending locale files. **Not touched:** `crates/doc`,
kernel, eval; `crates/engine` only if 1A left a gap.

**Acceptance criteria:**

- AC-1: create a workspace in the UI, add three Part Studios (one new, one existing file, one
  `.scdwg`), save → one `.scwks` + member files on disk; reopen → tree lists all members with
  correct kinds/names; active member reopens in its tab.
- AC-2: members open/close/switch as ordinary tabs (independent undo, camera, autosave per
  `DocSlot`); `MAX_OPEN = 32` behavior unchanged.
- AC-3: rename member changes only the manifest; the design's own name and file are untouched;
  references by other members keep working (they name files, not member names).
- AC-4: remove member (with unsaved changes) prompts, closes the tab, keeps the file; the
  manifest drops the entry; re-adding the same file restores it with a new id.
- AC-5: missing member file at open → workspace opens, member shows missing, rest usable;
  corrupted manifest → clear error, app usable.
- AC-6: browser: create/save/reopen a workspace in OPFS across a reload (handles/prune
  machinery, `disk.rs:105-136`); Save As to disk keeps member handles working.
- AC-7: `cargo xtask ci` green for touched paths (ui-containers, ui-modules, i18n, lists,
  wasm, web-offline-test).
- AC-8: no regression to plain-design workflows: start page, recent designs, `doc.open`, tabs
  all behave exactly as before when no workspace is open.

**Automated tests:** ui-egui scenario tests for the tree and open flow (per
`.agents/skills/solidcraft-tests/SKILL.md`; UI scenarios exist for panels/dialogs); control-
channel tests driving `workspace.*` through `engine.execute`; engine tests extended where 1B
adds interception behavior.

**Manual tests (browser, per `docs/assessment/BROWSER_VALIDATION.md` method):** full workflow
on this host — create workspace, model a plate in Part Studio 1 (the
`MECHANICAL_WORKFLOW_TEST.md` script), add Part Studio 2, save, reload, reopen, verify tree +
tabs + geometry; screenshots in the session handoff.

**Risks:** panel-kind registration touching the production registry (contained, but it is a
shared file — keep the diff additive); OPFS flat-name collisions (mitigation + test above);
start-page changes regressing recent-files behavior (AC-8 guards); upstream churn in
`documents.rs`/`home.rs` (pin policy).

---

## Phase 1C — Cross-design dependencies (stale detection + explicit update)

**Goal:** the user can see which members are stale and update them explicitly, with existing
semantics (snapshot + explicit update) made visible and one-action convenient.

### Scope

1. Stale view: `workspace.check` results (1A) + per-open-member `component.links` data
   (`crates/engine/src/cmd/component_link.rs:7235-7527`) drive tree badges and tab badges
   (1B hooks). Closed members show file-presence status; open members show link-changed status.
2. `workspace.update_references` (window-orchestrated): for each open dependent member, run
   `component.update_links` **in that member's tab** (sidesteps `assembly.propagate`'s lock
   refusals, `where_used.rs:399-410`); batch through the existing coalescing where sensible
   (`lib.rs:1087-1096`); report per-member `updated`/`unchanged`/`failed` using the existing
   result shape (`component_link.rs:116-122`).
3. Error surfacing: link problem strings (`component_link.rs:342-362`), failed updates, and
   missing sources shown in the tree/status line; the folder-permission prompt
   (`link_folders_prompt`) keeps its meaning — workspace members are inside the workspace
   folder, always the allowed case (`linked_source.rs:347-357`).
4. The existing tab-return auto-refresh (`linked_source::update_changed`,
   `linked_source.rs:313-391`) stays as-is; the workspace adds no automatic update path
   (architecture §5.3: no silent geometry changes).
5. `inspect.where_used` remains the tool for cross-folder dependent search; the workspace tree
   may offer "find dependents" on a member (command exists, `where_used.rs:46-63`).

**Dependencies:** 1A (commands), 1B (tree/badges).

**Files/crates likely to change:** `crates/ui-egui/src/workspace.rs` (badges + update action),
`crates/ui-egui/src/linked_source.rs` (only if stamp bookkeeping needs a workspace hook —
prefer none), `crates/engine/src/cmd/workspace.rs` (check refinement), locale pending files.
**Not touched:** `crates/doc`, kernel, eval, `component_link.rs` internals.

**Acceptance criteria:**

- AC-1: edit + save Part Studio A; switch to dependent B → B's badge shows stale (via the
  existing stamp machinery); "Update references" → B's geometry matches A's new state (volume
  checked numerically, the assessment's 6000→8000 mm³ pattern).
- AC-2: update with a deleted source file → clear error, old bodies kept, no crash, badge stays
  stale until resolved.
- AC-3: update with a source that now fails to evaluate → per-link failure reported, other
  links unaffected (the `linked_source.rs:309-312` guarantee).
- AC-4: each update is one undo step per design; `edit.undo` restores the previous geometry.
- AC-5: no automatic geometry change without user action (test: open a stale dependent, wait,
  switch tabs — the existing auto-refresh may act only within allowed folders and is itself
  undoable; the workspace action acts only on demand).
- AC-6: `cargo xtask ci` green.

**Automated tests:** engine test: two designs, insert + edit + update (volume numbers); ui-egui
scenario: badge appears/clears; control-channel test for `workspace.update_references`
dry behavior; hostile tests for the new command.

**Manual tests:** browser workflow — model A, insert into B (assembly), edit A, save, see
badge in B, update, verify geometry; repeat with A deleted; screenshots.

**Risks:** stamp bookkeeping complexity (reuse, don't reinvent); batch undo semantics
(coalescing exists — verify one-step-per-design behavior); users expecting live updates (UI
wording must say "update", never "sync"/"live").

---

## Phase 1D — Assembly integration

**Goal:** the assembly workflow feels like one document: insert Part Studio geometry from the
workspace tree, place instances, persist, and propagate source updates.

### Scope

1. Insert from the tree: context action "Insert into assembly" on a Part Studio member runs
   `component.insert_design` with the member's file path resolved by the window (member id →
   path, architecture §4.4); options panel reuses the existing Insert Design dialog options
   (`structure`/`flexible`, `crates/ui-egui/src/linked_source.rs:13-20`,
   `dialogs_insert_design`).
2. Instance positioning: existing occurrence placement/joint machinery (same-design joints are
   the supported case; flexible linked occurrences give motion — assessment §1.3). No new
   placement code.
3. Assembly persistence: an Assembly member is an ordinary design; its `DesignLink`s are
   relative to its own folder = the workspace folder; saving the workspace saves it. Drawing
   members' sources resolve to sibling member files by path (`drawing.rs:314-318`).
4. Source update propagation: covered by 1C's update action; 1D verifies the assembly case
   end-to-end (linked occurrence geometry refreshes; joints on linked faces survive via
   `Feature::link_faces`, `document.rs:6068-6072`).
5. Conventions documented (book/glossary): Part Studio = design for parts; Assembly = design
   for bringing parts together; a design can be both (it is just a file); member kind is a
   workspace display grouping, not a file difference (`.scprt`/`.scasm` are labels,
   `crates/io/src/lib.rs:351-357`).

**Dependencies:** 1A, 1B, 1C.

**Files/crates likely to change:** `crates/ui-egui/src/workspace.rs` +
`context_menu.rs` (insert action), `linked_source.rs` (only if the insert options need a
workspace path source — prefer reusing `insert_design_options`), locale pending files.
**Not touched:** `crates/doc`, kernel, eval, `component_link.rs` internals.

**Acceptance criteria:**

- AC-1: insert Part Studio A into Assembly from the tree → component + occurrence appear with
  A's bodies (volume verified); link recorded with fingerprint; `component.links` lists it.
- AC-2: insert with `structure: true` mirrors A's component tree (`LinkTree`,
  `document.rs:6448-6479`); joints on linked faces survive an update (AC-4 of 1C pattern).
- AC-3: cycle refusal: inserting an Assembly into a Part Studio it depends on → `LinkCycle`
  error, no partial state (`component_link.rs:4090-4100`).
- AC-4: edit A → update → assembly instance geometry refreshes; occurrence transforms and
  joints preserved (existing `LinkTree` identity preservation).
- AC-5: save workspace → close → reopen → assembly shows instances, links intact, no
  re-insert needed (the `Import` feature embeds geometry so it reopens without A,
  `document.rs:3990-4011`; with A present, update works).
- AC-6: `cargo xtask ci` green.

**Automated tests:** engine tests: insert + structure + update + joint survival (volume/joint
state numbers); cycle refusal test; ui-egui scenario: tree insert action; control-channel test.

**Manual tests:** browser: two Part Studios + assembly + drawing from the workspace; STEP
export of the assembly (existing `file.export_step`); reopen; screenshots.

**Risks:** cross-design joints don't exist (only flexible linked occurrences — assessment
§1.3): the UI must not imply cross-design mating; assembly maturity is early (4/19 pieces,
TECHNICAL_GAP_ANALYSIS P1.3) — set expectations in the handoff; insert-into-open-assembly
requires the assembly tab to be active (window orchestration detail).

---

## Phase 1E — Regression and reliability

**Goal:** prove the layer is durable at scale and in the browser; lock the workflow in as a
permanent regression asset.

### Scope

1. Full document round-trip tests: workspace with N members of all kinds → save → close →
   reopen → verify manifest, members, links, geometry (volumes), undo stacks per member.
2. Cross-design update tests: the 1C/1D scenarios as permanent tests, including failure paths
   (deleted source, failing source, cycle).
3. Multiple Part Studio tests: 20-member workspace — tree performance, lazy open (only the
   active member evaluates), tab cycling, save all.
4. Large-document tests: one large design member (near the 256 MiB container limit behavior —
   use a moderately large generated design, not a 256 MiB fixture) + many small members;
   measure open/save times on desktop and web.
5. Corruption tests: truncated `.scwks`, manifest with unknown fields (newer-file tolerance),
   missing member files, duplicate member ids (hostile), path traversal in member paths.
6. Web reliability: OPFS create/save/reload/reopen; recovery after simulated crash (kill
   mid-save patterns per `recovery.rs`); quota-exceeded behavior (report error, keep app
   usable); `xtask web-offline-test` and `web-api-test` green with workspace commands.
7. Regression asset: extend the M1 planned workflow script (`docs/product/ROADMAP.md:35-36`,
   `docs/development/phases/README.md` "regression workflow asset") to cover the workspace
   workflow headlessly (CLI/control channel): create workspace → model → insert → update →
   save → reopen → verify volumes.
8. Performance baseline: record workspace open/save times (desktop + web) before/after; a >20%
   regression blocks completion (phases README rule).

**Dependencies:** 1A–1D.

**Files/crates likely to change:** test files only (`crates/engine/src/schema/`,
`crates/io/src/design/` tests, `crates/ui-egui` scenarios, `scripts/`, `tests/`); possibly
small fixes found by tests (each fix gets its own regression test, permanent).

**Acceptance criteria:**

- AC-1: every round-trip/failure test above passes; known-failing lists untouched or honestly
  updated (never mark untested as passing).
- AC-2: 20-member workspace opens in the tree without evaluating members (measure: no model
  evaluation until a tab opens); switching tabs stays interactive.
- AC-3: web: workspace survives reload; recovery offers unsaved members; no quota crash.
- AC-4: regression script runs headlessly and exits 0 on a clean checkout.
- AC-5: performance numbers recorded in the handoff; no >20% regression vs the 1B baseline.
- AC-6: `cargo xtask ci --all` green; `cargo xtask wasm`, `web-offline-test`, `web-api-test`
  green.

**Automated tests:** as listed in scope 1–5 (these are the tests); the regression script is
automated too.

**Manual tests:** browser endurance session: build a real small project (3 Part Studios, 1
assembly, 1 drawing), close the browser mid-work, reopen, recover, finish; record in handoff
with screenshots (the assessment's validation pattern).

**Risks:** large-fixture size vs repo hygiene (generate designs in tests, don't commit big
binaries); web quota behavior is browser-dependent (report, don't promise); upstream churn
during a long phase (pin per ROADMAP "Ongoing").

---

## Cross-phase rules

- **One topic per phase; one phase at a time** (phases README). Each phase ends with: all ACs
  evaluated PASS/FAIL/NOT TESTED, session handoff written (`docs/development/sessions/`),
  `cargo xtask ci` green for touched paths, commit.
- **No silent semantics changes:** the workspace never claims live references; UI wording says
  "update references" (1C).
- **Upstream discipline:** every change additive where possible; the fork owns its pin
  (ROADMAP "Ongoing"); `crates/doc`/kernel/eval stay untouched in every phase.
- **Reversibility:** each phase can be reverted independently (1A is a new crate + additive
  modules; 1B–1D are UI layers over commands; nothing migrates existing files).
- **Honest limitations:** deferred items (live references, document-level undo, member
  duplication, workspace backups, OPFS subdirectories) are recorded in the handoffs, not
  forgotten (phases README rule 4).

## Recommended first implementation task

**1A-T1: scaffold `crates/workspace` with the data model and passing round-trip tests.**
Concretely: create the crate (Cargo.toml, lib.rs), `Workspace`/`Member`/`MemberKind`/`Metadata`
per architecture §3.3, id allocation via `solidcraft_geom::ids`, limits + validation, and unit
tests for serde round-trip, id stability, duplicate-id rejection and hostile input. No format
family, no io, no engine yet — this task is independently testable (`cargo test -p
solidcraft-workspace`), touches nothing shared, and de-risks the only genuinely new code in
the plan. Follow-up tasks in order: 1A-T2 format family + build.rs, 1A-T3 io container +
detection, 1A-T4 engine commands + schemas, 1A-T5 gates/locales.