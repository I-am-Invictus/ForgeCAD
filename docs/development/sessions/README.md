# Session handoffs (ForgeCAD product)

One handoff file per work session. Naming (adapted from the original ForgeCAD
project's `SESSION_YYYY-MM-DD_PHASE-X[_N].md` convention):

```text
SESSION_YYYY-MM-DD_TOPIC.md          (e.g. SESSION_2026-12-08_CONSOLIDATION.md)
SESSION_YYYY-MM-DD_PHASE-X.md        (phase sessions keep the phase suffix)
```

The newest file is the latest state. Source of the discipline: archived ForgeCAD
`AGENTS.md` §8, `docs/development/SESSION_PROTOCOL.md`, `sessions/README.md`
(disposition in `docs/decisions/MIGRATION-FROM-FORGECAD.md`).

## Quality bar

A handoff must let a fresh session continue **without asking the previous model
anything**. Required contents: session identification (date, branch, base commit,
objective, outcome), work completed, verification (exact test/build results),
current state, outstanding work, exact prioritized continuation instructions (file
paths, commands, expected results), and git state. "Continue development" and
"finish the remaining issues" are incomplete handoffs.

## Evidence labeling (retained lesson)

Every claim is labeled by how it was known:

- **[verified]** — observed directly in this session (command output, file read).
- **[re-verified]** — re-run and confirmed at the recorded commit.
- **[reported]** — taken from another session's record without re-running.
- **[unverified]** — flagged explicitly, never presented as fact.

Lesson retained from the original project: its Phase 1 session committed code
without a handoff; a later reconciliation session had to reconstruct the record and
label reported-vs-re-verified results (they differed — FPS 41.7 reported vs 52.66
re-verified). Nothing is claimed as verified that was not actually observed.

## Context-budget discipline (retained)

Assess whether a handoff is needed at ~60–70% of practical context capacity; at ~80%
prioritize a safe handoff over starting new work. After any context compaction:
re-read the status documents and the latest handoff, re-inspect git state, and verify
against real code before continuing — a compacted summary is never the sole source of
technical truth.