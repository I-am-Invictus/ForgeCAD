# Architecture decision records (ForgeCAD product)

ADRs in this directory record decisions that constrain the ForgeCAD product built on
this fork. Format: short, numbered, immutable once accepted (supersede with a new ADR
instead of editing). Naming: `ADR-NNNN-kebab-title.md`.

| # | Title | Status | Date |
|---|---|---|---|
| [ADR-0001](ADR-0001-solidcraft-foundation.md) | SolidCraft is the ForgeCAD foundation | Accepted | 2026-12-08 |

## Relationship to other decision records

- **Upstream SolidCraft decisions** live elsewhere in this repository and are not
  duplicated here: `docs/design/` (accepted subsystem designs, e.g.
  `ui-architecture.md` D1–D18, `kernel-layer.md`), `docs/rfcs/`, and
  `docs/roadmap-detail.md`. ADRs here only record *product/fork* decisions.
- **The original ForgeCAD project's ADRs** (0001–0006) live in the archived
  repository `/home/nmc220/code/ForgeCAD/docs/decisions/`. Their disposition:
  0001 (governed workflow) — methodology absorbed into `docs/development/`;
  0002 (kernel deferral) — moot; 0003 (truck kernel) — superseded by ADR-0001 here;
  0004 (persistence format) — concepts absorbed into `docs/product/`;
  0005 (Playwright E2E) — methodology retained for the parked frontend option;
  0006 (sketch solver) — superseded by the foundation's solver.
  See `docs/decisions/MIGRATION-FROM-FORGECAD.md` §6.

## Conventions (carried over from the original project)

- Sections: Context / Decisions / Consequences / Alternatives considered.
- Status values: `Proposed` / `Accepted` / `Superseded by ADR-NNNN`.
- Any phase that makes a binding technical choice (workspace format, kernel policy,
  solver approach, test framework, threading) adds an ADR here.