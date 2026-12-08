# Mechanical workflow test — 80 × 50 × 8 mm plate in the browser app

**Date:** 2026-12-08 · **Baseline commit:** `643b185a3f` · **App:** SolidCraft web build v0.57.0
**Test part:** 80 × 50 × 8 mm plate, R5 corner fillets on the four vertical edges, one 6 mm
through-hole, circular pattern of 4 holes, thickness edit 8 → 12 mm, STEP export + re-import.

## Method (honesty about what was driven)

The workflow was executed **inside the live browser application** (release build served locally,
Chrome 159), through the app's own command bridge `window.solidcraft.execute(...)`. That bridge is
the same command path the ribbon, dialogs and context menus invoke (`docs/browser-api.md`: "Calls
use the same command ids, parameters, control handlers and undo history as the desktop control
channel"); it is also how the project's own CI validates the browser build
(`xtask web-api-test`). It is **not** the CLI: no `solidcraft-cli` process was involved, every
operation ran on the browser's wasm engine, in the browser's UI thread, against the browser's
document and file system (OPFS).

Separately, `BROWSER_VALIDATION.md` §3.4 proves that real mouse/keyboard input drives the same UI
(ribbon clicks open the sketch and extrude dialogs; canvas clicks create a sketch on a picked plane
and draw a line with the Line tool; right-click opens the context menu; middle-drag orbits; wheel
zooms; Ctrl+Z/Y undo/redo). The workflow below therefore tests the browser app end-to-end; the
interactive-input evidence is complementary, not a substitute.

Every volume below is compared against the **analytic** value computed independently
(corners removed by an R5 fillet = `4·(1−π/4)·r²·t`; a 6 mm through-hole = `π·3²·t`).

## Step-by-step results

| # | Operation | Command(s) | Result |
|---|---|---|---|
| 1 | Create a new design | `file.new {name:"Test plate"}` | ✅ design created |
| 2 | Parameters | `parameters.add` ×3 | ✅ `thickness=8 mm`, `width=80 mm`, `height=50 mm` listed |
| 3 | Sketch on principal plane | `sketch.create {plane:"XY"}` | ✅ sketch id 1 on XY |
| 4 | Centered rectangle | `sketch.draw.dimensioned {command:"sketch.rectangle.center", center:[0,0], corner:[40,25], dimensions:{width,height}, locate:true}` | ✅ 4 curves, 6 constraints; sides `l1..l4`, corners `p1..p4` |
| 5 | Fully constrain | `sketch.solve` | ✅ **dof 0**, status `solved`, 1 profile — fully constrained |
| 6 | Extrude to solid | `solid.extrude {distance:"thickness", direction:"positive"}` | ✅ `Extrude1`, volume **31 999.999999999996** (expected 32 000) |
| 7 | Fillet 4 vertical edges R5 | `solid.fillet {edges:[[±40,±25,4]], radius:5}` | ✅ `Fillet1`, volume **31 828.318530717956** (expected 31 828.31853071796) |
| 8 | Through-hole | `solid.hole {position:[15,0,8], diameter:6}` (depth defaults to through-all) | ✅ `Hole1`, volume **31 602.12385965949** (expected 31 602.123859659492) |
| 9 | Circular pattern of the hole | `solid.pattern.circular {features:["Hole1"], axis:"Z", count:4, angle:360}` | ✅ `CircularPattern1`, volume **30 923.539846484102** (expected 30 923.539846484095) |
| 10 | Edit extrusion thickness 8 → 12 mm | `parameters.change {name:"thickness", expression:"12 mm"}` | ✅ volume **46 385.30976972615** (expected 46 385.30976972615) |
| 10b | Downstream recompute check | `document.inspect {timeline:true}` | ✅ `Extrude1`, `Fillet1`, `Hole1`, `CircularPattern1` all present, **no errors, no warnings** |
| 11 | Export STEP | `file.export_step {path:"/opfs/test-plate.step"}` | ✅ 32 870 bytes, `ISO-10303-21` / AP242 header, 1 495 entities, `MANIFOLD_SOLID_BREP`, body name `Plate` |
| 12 | Import STEP into a new design | `file.new` + `file.insert_step {path:"/opfs/test-plate.step"}` | ✅ body `Plate` in component `test-plate`, **no warnings** |
| 13 | Verify imported geometry | `inspect {measure:true}` | ✅ volume **46 385.309769726155** vs 46 385.30976972615 (identical to 14 significant digits) |

Screenshots: `screenshots/10-sketch.png` (fully constrained sketch), `12-pattern.png` (finished
part: filleted plate, 4 patterned holes), `13-thickness-12.png` (after the thickness edit),
`14-imported.png` (re-imported STEP).

## Geometry validation

- Extrude: exact (32 000 mm³ within 4e-12).
- Fillet: exact against the analytic corner-removal formula to 1e-11 — the kernel's R5 rounds are
  geometrically correct, not approximate.
- Hole and pattern: exact against `π·r²·t` per hole.
- Thickness edit: the whole downstream chain (fillet, hole, 4-hole pattern) recomputed to the exact
  analytic value for the new thickness — **persistent references survived the edit** (the fillet's
  edges and the hole's face attachment were re-found on the changed body).
- STEP round-trip: volume preserved to 14 significant digits; the import kept the body name and
  produced no warnings. (SolidCraft's STEP reader keeps the file's B-rep as exact records, so the
  round-trip is lossless for analytic geometry.)

## Discrepancies and notes

1. **None of the 13 operations failed.** Every step completed in the browser with correct geometry.
2. The workflow used the command bridge for the modeling steps. Pure-click completion of every step
   (e.g. picking each fillet edge by clicking it in the viewport) was not attempted; the UI-level
   equivalents (dialogs, selection, context menu) were verified separately in
   `BROWSER_VALIDATION.md` §3.4, and the dialogs for these very commands were observed opening.
3. `sketch.draw.dimensioned` with `locate: true` produced a fully constrained centered rectangle in
   one atomic step; a manual constraint-by-constraint sketch (coincident + H/V + dimensions) is
   supported by the same command set (`sketch.constraint.*`, `sketch.dimension`) but was not
   re-run here.
4. The hole was placed with `solid.hole` on the top face at (15, 0, 8); the circular pattern then
   produced holes on a 15 mm bolt circle at 0/90/180/270°, all inside the plate.
5. Timing (bridge, warm): extrude 212 ms, fillet 152 ms, hole 275 ms, pattern 152 ms; the
   thickness edit plus full recompute settled within ~2 s. All well inside interactive range on
   software rendering.

## Conclusion

The browser application performs a complete, correct parametric mechanical workflow — sketch with
real constraints, feature creation, edge selection by coordinate, parametric edit with downstream
recompute, and lossless STEP export/import — with exact geometry at every step.