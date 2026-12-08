# Subsystem designs (ForgeCAD product)

This directory holds subsystem design documents for the ForgeCAD product layer built
on this fork — the designs that go below an ADR's decision and above implementation.

**Currently empty by intent.** The first subsystem designs will come from milestone
M2 (workspace/document layer — `docs/product/ROADMAP.md`) and M3 (UI shell
customization), and will be written as part of those phases' design steps, not before.
Premature design here was explicitly avoided: ADR-0001 leaves the workspace
architecture open on purpose.

Relationship to upstream documents (not duplicates):

- Upstream SolidCraft subsystem designs live in `docs/design/` (e.g.
  `ui-architecture.md`, `kernel-layer.md`, `persistent-naming-proposal.md`).
- Product/fork subsystem designs (workspace layer, shell presets implementation,
  regression harness) land here.
- The original ForgeCAD project's subsystem designs (`SYSTEM_OVERVIEW.md`,
  `DOCUMENT_MODEL.md`, `FEATURE_ENGINE.md`, `GEOMETRY_KERNEL.md`,
  `SKETCH_SOLVER.md`, `PERFORMANCE.md`) remain in the archived repository;
  `DOCUMENT_MODEL.md` is the design reference for M2.