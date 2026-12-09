# `regression/` — the M1 mechanical workflow regression asset

A headless, CLI-runnable regression test for the product's core parametric workflow,
closing the **M1** item in `docs/product/ROADMAP.md` ("Add the workflow script as a
repo-level regression asset (`regression/` + a run script using the CLI)") and
formalising `docs/assessment/MECHANICAL_WORKFLOW_TEST.md` as a permanent check. The
design is `docs/development/testing/TEST_STRATEGY.md` §5.3 and §6 Workflow 1.

It builds an **80 × 50 × 8 mm plate**, adds **R5 corner fillets** on the four vertical
edges, a **6 mm through-hole**, a **circular pattern of 4 holes**, edits the thickness
**8 → 12 mm** with a full downstream recompute, then **exports STEP and re-imports it** —
and asserts the geometry at every step against the analytic values.

## Files

| File | What it is |
|---|---|
| `mechanical_workflow.json` | the workflow: the command script the CLI runs (model → checkpoints → timeline → STEP export). |
| `roundtrip.json` | the STEP half: re-imports the exported file into a fresh design and measures it. |
| `expected.json` | the expectations: the analytic volume series, the timeline features, the reopen and round-trip volumes, the tolerance. |
| `run.py` | the runner: drives the CLI in a temporary folder, asserts every expectation, exits 0 on a clean checkout. Standard library only. |

## Running it

```sh
cargo build -p solidcraft-cli        # a debug build is enough
python3 -I regression/run.py
```

`run.py` finds the CLI via `$SOLIDCRAFT_CLI`, else `target/debug/solidcraft-cli`, else
`target/release/solidcraft-cli`, else `solidcraft-cli` on `PATH`. It prints one `ok` line
per check and a final `PASS`/`FAIL`, exiting non-zero on any failure. It can be run from
any directory; it locates the assets relative to its own path.

The workflow and round-trip scripts run in a **temporary folder** (the runner's `cwd`),
and their `file.export_step` / `file.insert_step` paths are **relative** (`test-plate.step`),
so the STEP file is written and read inside that temporary folder and never lands in the
repository. Running `mechanical_workflow.json` by hand (`solidcraft-cli run
regression/mechanical_workflow.json`) writes `test-plate.step` into the current folder —
`run.py` is the intended way to run it.

## What it checks

1. **Analytic volume series** — a `document.inspect {measure:true}` checkpoint after every
   feature, each compared to the analytic value within `tolerance_mm3` (1e-6 mm³):

   | checkpoint | analytic volume (mm³) | formula |
   |---|---|---|
   | extrude | 32000 | `80·50·8` |
   | fillet | 31828.31853071796 | `80·50·8 − 4·(1−π/4)·5²·8` |
   | hole | 31602.123859659496 | `fillet − π·3²·8` |
   | pattern | 30923.539846484102 | `hole − 3·π·3²·8` |
   | thickness-12 | 46385.30976972615 | `80·50·12 − 4·(1−π/4)·5²·12 − 4·π·3²·12` |

   `MECHANICAL_WORKFLOW_TEST.md` shows the kernel reproduces each of these to ~1e-12, so
   the expectations are the **analytic** values (independent ground truth), not snapshots
   of one build.
2. **Clean timeline** — `document.inspect {timeline:true}` lists
   `Sketch1, Extrude1, Fillet1, Hole1, CircularPattern1`, with **no error and no warning**
   on any feature (the thickness edit's persistent references survived the recompute).
3. **STEP export** — the exported file exists and starts with `ISO-10303-21`.
4. **Save-and-reopen** — `eval` on the saved `.sc` reproduces the final volume and the
   feature history.
5. **STEP round-trip** — re-importing the exported STEP into a fresh design preserves the
   volume (SolidCraft's STEP reader keeps analytic B-rep as exact records, so the
   round-trip is lossless; the re-imported volume matches to ~14 significant digits).

## Design notes

- **The workflow carries its own checkpoints.** The `document.inspect {measure:true}`
  steps after each feature are what make one `solidcraft-cli run --results` verify the
  whole series; `run.py` locates them by parsing the script (never by a hardcoded index),
  so the script can grow without breaking the runner.
- **`run.py` maps checks to the script by structure**, reading `mechanical_workflow.json`
  and `roundtrip.json` to find the measure/timeline steps, so the expectations and the
  scripts stay in sync by construction.
- **Order, and where the "cut" is.** `TEST_STRATEGY.md` §5.3 sketches the workflow as
  *sketch → extrude → cut → fillet → pattern → …*; this asset follows the proven
  `MECHANICAL_WORKFLOW_TEST.md` order — extrude → **fillet → hole** → pattern → edit — where
  the **hole is the material-removal (cut) step**. The fillet precedes the hole because the
  assessment filleted the bare plate's vertical corners first.
- **The runner is a real test, not a formality.** Perturbing any expected volume makes it
  exit 1 with the offending check named (verified during development).

## Provenance

- Spec and measured series: `docs/assessment/MECHANICAL_WORKFLOW_TEST.md`
  (baseline commit `643b185a3f`, SolidCraft web build v0.57.0). That assessment drove the
  workflow through the browser's command bridge; this asset drives the **same command ids
  and parameters** through `solidcraft-cli`, which shares the engine and the control path
  (`docs/browser-api.md`).
- Layer placement and pass criteria: `docs/development/testing/TEST_STRATEGY.md` §5.3, §6
  Workflow 1.

## Running in CI (follow-up)

The asset is designed to run on the merge-queue/main lane (not the per-commit fast lane),
per `TEST_STRATEGY.md` §7.3, alongside the existing `tests/fixtures/w23-*/validate.py`
checkers that `.github/workflows/ci.yml` already invokes. Wiring a job in — build
`solidcraft-cli`, then `python3 -I regression/run.py` — is a deliberate follow-up so this
change stays to the asset itself.