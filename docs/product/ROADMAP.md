# ForgeCAD roadmap (product)

- **Status:** Initial draft, 2026-12-08. Derived from the foundation decision
  (ADR-0001), the comparison's milestone plan (ForgeCAD archived
  `docs/SOLIDCRAFT_COMPARISON.md` §14–15), and the assessment's recommendations
  (`docs/assessment/`). **No dates are committed** — milestones are ordered by
  dependency, not schedule. This roadmap governs the ForgeCAD product built on this
  fork; it does not replace upstream SolidCraft's own `ROADMAP.md`.
- **Execution discipline** (carried over from the original project): one milestone at
  a time; a milestone is complete only when every acceptance criterion is evaluated
  PASS / FAIL / NOT TESTED with evidence recorded in a session handoff
  (`docs/development/`).

## M0 — Consolidation (this repository) — COMPLETE 2026-12-08

SolidCraft established as the canonical ForgeCAD repository: assessment migrated to
`docs/assessment/`, product documentation and ADR-0001 created, migration record
written (`docs/decisions/MIGRATION-FROM-FORGECAD.md`). Original ForgeCAD repository
retained intact as archived reference. Repository ownership transition (GitHub
remotes) pending explicit approval — see the consolidation session handoff.

## M1 — Browser path proven on this host — EFFECTIVELY COMPLETE (2026-12-08)

Original goal (comparison §14.8): build/serve the web app on this arm64 host and
rebuild the representative part through the UI. The assessment already delivered
this evidence: trunk release build served locally, Chrome 159, full workflow through
the app's command bridge and real mouse/keyboard input, exact geometry, STEP
round-trip, OPFS persistence (`docs/assessment/BROWSER_VALIDATION.md`,
`docs/assessment/MECHANICAL_WORKFLOW_TEST.md`).

Remaining to call M1 formally closed:

- [ ] Verify WebGPU on a desktop GPU browser (manual steps recorded in
      `BROWSER_VALIDATION.md` §6) — optional, WebGL2 path already verified.
- [ ] Add the workflow script as a repo-level regression asset
      (`regression/` + a run script using the CLI), per comparison §15.3.

## M2 — Workspace / document layer — NEXT

Goal: the Onshape-shaped document workflow on top of the engine
(`docs/assessment/DOCUMENT_ARCHITECTURE.md` Approach A; PR-1, PR-3).

- [ ] Design phase first: one ADR + one phase spec covering the workspace file format
      (new format family vs folder + manifest), design ↔ Part-Studio mapping,
      assembly-design conventions, workspace-aware command resolution, save/open
      semantics, recovery integration, and navigation UX. **The workspace architecture
      is deliberately not decided by ADR-0001** — this is the next engineering phase.
- [ ] Implement the workspace layer additively (no changes to `crates/doc`, kernel or
      eval engine), reusing `insert_design` / `update_links` / `where_used` / drawing
      external sources.
- [ ] Accept snapshot + explicit-update cross-reference semantics initially; treat
      live references as a later ADR-level subsystem (PR-2).

Estimate carried from the comparison: ~1–2 person-weeks (±50%).

## M3 — UI customization pass toward the personal Onshape-style workflow

Goal: the interface feels like a personal Onshape without fighting the architecture
(`docs/assessment/UI_CUSTOMIZATION.md`).

- [ ] Track/implement the accepted `docs/design/ui-architecture.md` D4/D5 `shell`
      preset system so ribbon-vs-command-manager-vs-palette is a data choice (the one
      genuinely fork-relevant UI gap).
- [ ] First pass with zero code: Onshape keyboard profile (ships as
      `keyboard-profiles/onshape.json`), saved panel layout, theme, folded ribbon,
      app-bar order.
- [ ] Then contained code changes in value order: shell presets → new panel kinds →
      start page → context-menu/timeline rows. Preserve "everything is a command".

Estimate carried from the comparison: ~2–4 person-weeks, iterative.

## M4 — Gap closure as needed

Driven by actual use, in likely order (assessment §2):

- [ ] Drawings basics, if the product needs them early (PR-12; GD&T compliance is
      explicitly out of reach — treat as provisional).
- [ ] Assembly ergonomics as encountered (PR-11 items only as needed).
- [ ] Kernel edge cases actually hit on personal parts: add them to a local regression
      corpus; do not chase the 21 tracked upstream failures as a first task.
- [ ] Branding decision: if/when the fork is rebranded publicly, replace name/logo/icon
      artwork (SolidCraft Brand Licence boundary — comparison §11.1).

## Ongoing (every milestone)

- Keep changes concentrated in UI/workspace layers; pin upstream and cherry-pick
  deliberately (PR-21). Do not track upstream daily.
- Own the format migrations implied by the pin.
- Record every milestone's verification in a session handoff; update
  `docs/product/` documents when product truth changes.

## Explicitly not on this roadmap (ADR-0001 decision 6)

Cloud collaboration, real-time sync, PDM, MCP-driven product features, CAM, mobile
packaging, React frontend rewrite (parked option only), native multi-timeline
documents (PR-4, only with evidence).