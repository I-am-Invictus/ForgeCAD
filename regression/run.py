#!/usr/bin/env python3
"""Regression runner for the M1 mechanical workflow asset.

Runs ``regression/mechanical_workflow.json`` headlessly through ``solidcraft-cli``
in a temporary folder, then asserts, against ``regression/expected.json``:

  1. the analytic volume series (a ``document.inspect {measure:true}`` checkpoint
     after every feature: extrude, fillet, hole, pattern, thickness-12 edit),
  2. a clean timeline (the expected features, no error and no warning on any),
  3. the STEP export exists and carries the ``ISO-10303-21`` header,
  4. save-and-reopen (``eval`` on the saved ``.sc``) reproduces the volume and
     the feature history,
  5. the STEP round-trip (``regression/roundtrip.json`` re-imports the export
     into a fresh design) preserves the volume.

Exits 0 when every check is green on a clean checkout, 1 otherwise.

Usage (from the repository root)::

    cargo build -p solidcraft-cli          # debug build is enough
    python3 -I regression/run.py

The CLI is located via ``$SOLIDCRAFT_CLI``, else ``target/debug/solidcraft-cli``,
else ``target/release/solidcraft-cli``, else ``solidcraft-cli`` on ``PATH``.
Standard library only, like the ``tests/fixtures/*/validate.py`` checkers.
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
ASSETS = REPO / "regression"
WORKFLOW = ASSETS / "mechanical_workflow.json"
ROUNDTRIP = ASSETS / "roundtrip.json"
EXPECTED = ASSETS / "expected.json"


def find_cli() -> str:
    env = os.environ.get("SOLIDCRAFT_CLI")
    if env:
        path = Path(env)
        if path.is_file():
            return str(path)
        sys.exit(f"SOLIDCRAFT_CLI={env!r} is not a file")
    for candidate in (REPO / "target" / "debug" / "solidcraft-cli",
                      REPO / "target" / "release" / "solidcraft-cli"):
        if candidate.is_file():
            return str(candidate)
    on_path = shutil.which("solidcraft-cli")
    if on_path:
        return on_path
    sys.exit("solidcraft-cli not found; build it with `cargo build -p solidcraft-cli` "
             "or set SOLIDCRAFT_CLI to its path")


def inspect_steps(script: dict, want: str) -> list:
    """Indices of the ``document.inspect`` steps asking for ``want`` (measure/timeline)."""
    return [i for i, cmd in enumerate(script["commands"])
            if cmd.get("command") == "document.inspect" and cmd.get("params", {}).get(want)]


def body_volume(step: dict) -> float:
    """Sum ``volume_mm3`` over every body of a measure step's document state."""
    return sum(float(b.get("volume_mm3", 0.0)) for b in step.get("bodies", []))


def check_volume(label: str, got, want, tol, failures: list) -> None:
    if got is None:
        failures.append(f"{label}: no volume measured (expected {want!r} mm^3)")
        return
    diff = abs(got - want)
    if diff > tol:
        failures.append(f"{label}: expected {want!r} mm^3, got {got!r} (diff {diff:.3e} > {tol:.0e})")
    else:
        print(f"  ok  {label} = {got!r} mm^3 (expected {want!r}, diff {diff:.2e})")


def check_timeline(label: str, timeline: list, want: list, failures: list) -> None:
    names = [f.get("name") for f in timeline]
    missing = [w for w in want if w not in names]
    flagged = [(f.get("name"), f.get("error"), f.get("warning"))
               for f in timeline if f.get("error") or f.get("warning")]
    if missing:
        failures.append(f"{label}: missing features {missing} (timeline has {names})")
    if flagged:
        failures.append(f"{label}: features with error/warning {flagged}")
    if not missing and not flagged:
        print(f"  ok  {label} = {names}, no errors or warnings")


def main() -> None:
    expected = json.loads(EXPECTED.read_text())
    tol = float(expected["tolerance_mm3"])
    series = expected["volume_series"]
    want_features = expected["timeline_features"]
    cli = find_cli()
    failures: list = []

    workflow = json.loads(WORKFLOW.read_text())
    measure_idx = inspect_steps(workflow, "measure")
    timeline_idx = inspect_steps(workflow, "timeline")
    if len(measure_idx) != len(series):
        sys.exit(f"workflow has {len(measure_idx)} measure checkpoints but "
                 f"expected.json lists {len(series)} volume_series entries")
    if len(timeline_idx) != 1:
        sys.exit(f"workflow must have exactly one timeline checkpoint, found {len(timeline_idx)}")

    print(f"CLI: {cli}")
    with tempfile.TemporaryDirectory(prefix="solidcraft-m1-") as tmp:
        tmp = Path(tmp)

        # 1-3: the workflow itself (model + checkpoints + timeline + STEP export + save).
        results_path = tmp / "results.json"
        proc = subprocess.run(
            [cli, "run", str(WORKFLOW), "--results", "--json-out", str(results_path),
             "--save", str(tmp / "design.sc")],
            cwd=str(tmp), capture_output=True, text=True)
        if proc.returncode != 0:
            sys.stdout.write(proc.stdout)
            sys.stderr.write(proc.stderr)
            sys.exit(f"workflow run failed (exit {proc.returncode})")
        results = json.loads(results_path.read_text())
        if not isinstance(results, list):
            sys.exit(f"workflow --json-out is not a step list: {type(results).__name__}")

        print("volume series (analytic checkpoints):")
        for k, entry in enumerate(series):
            check_volume(f"volume[{entry['check']}]",
                         body_volume(results[measure_idx[k]]), entry["volume_mm3"], tol, failures)

        print("timeline:")
        check_timeline("workflow timeline", results[timeline_idx[0]].get("timeline", []),
                       want_features, failures)

        step_file = tmp / "test-plate.step"
        header = expected["step_header"]
        if not step_file.is_file():
            failures.append(f"STEP export missing: {step_file}")
        else:
            head = step_file.read_text(errors="replace")[:64]
            if not head.startswith(header):
                failures.append(f"STEP header: expected to start with {header!r}, got {head!r}")
            else:
                print(f"  ok  STEP export present, header {header!r}, "
                      f"{step_file.stat().st_size} bytes")

        # 4: save-and-reopen reproduces geometry and feature history.
        reopen_path = tmp / "reopen.json"
        proc = subprocess.run([cli, "eval", str(tmp / "design.sc"), "--json-out", str(reopen_path)],
                              cwd=str(tmp), capture_output=True, text=True)
        if proc.returncode != 0:
            failures.append(f"reopen (eval design.sc) failed (exit {proc.returncode}): "
                            f"{proc.stderr.strip() or proc.stdout.strip()}")
        else:
            reopened = json.loads(reopen_path.read_text())
            check_volume("reopen volume", reopened.get("total", {}).get("volume_mm3"),
                         expected["reopen_volume_mm3"], tol, failures)
            check_timeline("reopen timeline", reopened.get("timeline", []), want_features, failures)

        # 5: STEP round-trip into a fresh design preserves the volume.
        roundtrip = json.loads(ROUNDTRIP.read_text())
        rt_measure = inspect_steps(roundtrip, "measure")
        rt_path = tmp / "roundtrip_results.json"
        proc = subprocess.run([cli, "run", str(ROUNDTRIP), "--results", "--json-out", str(rt_path)],
                              cwd=str(tmp), capture_output=True, text=True)
        if proc.returncode != 0:
            failures.append(f"roundtrip run failed (exit {proc.returncode}): "
                            f"{proc.stderr.strip() or proc.stdout.strip()}")
        else:
            rt_results = json.loads(rt_path.read_text())
            if not isinstance(rt_results, list) or len(rt_measure) != 1:
                failures.append("roundtrip produced an unexpected result shape")
            else:
                check_volume("roundtrip volume", body_volume(rt_results[rt_measure[0]]),
                             expected["roundtrip_volume_mm3"], tol, failures)

    print()
    if failures:
        print(f"FAIL: {len(failures)} check(s) failed:")
        for failure in failures:
            print(f"  - {failure}")
        sys.exit(1)
    print("PASS: M1 mechanical workflow regression asset — all checks green.")


if __name__ == "__main__":
    main()