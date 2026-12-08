# ForgeCAD product vision

- **Status:** Initial draft, 2026-12-08. Based on established project evidence only:
  the original ForgeCAD project identity (ForgeCAD `AGENTS.md` §1, archived), the
  foundation decision (ADR-0001), and the SolidCraft assessment (`docs/assessment/`).
- **Product name:** ForgeCAD. Foundation: SolidCraft (this repository), pinned and
  customized as a personal fork.

## What ForgeCAD is

ForgeCAD is a **personal, browser-based, Onshape-inspired parametric CAD application**
for designing real mechanical parts. It is a single-user tool: designs are local
files, there is no cloud service, no accounts, and no collaboration.

The application is built on the SolidCraft foundation (this repository): a Rust
parametric CAD engine — sketch solver, B-rep geometry kernel, feature timeline,
persistence — with an egui-based interface that compiles to both a native desktop app
and the browser via WebAssembly. The browser build was verified end-to-end on the
development host (`docs/assessment/BROWSER_VALIDATION.md`,
`docs/assessment/MECHANICAL_WORKFLOW_TEST.md`).

## The workflow it serves

An Onshape-shaped document model (originally specified in the ForgeCAD project,
archived at `docs/architecture/DOCUMENT_MODEL.md`):

```text
Document (workspace container)
├── Part Studio A   (origin + reference geometry, N bodies, ONE shared ordered history)
├── Part Studio B   (same shape, independent)
├── Assembly        (instances of parts, joints/mates)
└── Drawings        (views of parts/assemblies)
```

The user sketches constrained 2D profiles, builds parametric solid features (extrude,
cut, fillet, chamfer, shell, holes, patterns, …), edits parameters, and watches the
timeline recompute with references surviving the edits. Multiple Part Studios live in
one document; an assembly brings Part Studios together; drawings document the result.
Initial bridging of "Document" and "Part Studio" onto SolidCraft's design model is
recorded in ADR-0001; the workspace architecture itself is deliberately not finalized
here (next engineering phase).

## Product principles

Carried over from the original ForgeCAD project rules (archived `AGENTS.md` §3) and
kept binding for the fork:

1. **Real geometry only.** Every geometric result comes from a genuine CAD kernel
   computation — B-rep topology, exact surfaces, real Boolean operations. Never mesh
   approximation standing in for solid modeling; never fake CAD operations.
2. **The renderer never computes geometry.** Viewports tessellate and draw; they do
   not model.
3. **The engine is independent of the interface.** The modeling engine compiles and
   tests headlessly with zero DOM/WebGL dependencies; the UI is a thin
   presentation/input layer that holds no model truth.
4. **Correctness over UI completeness.** A correct ugly box beats a beautiful fake
   one. Geometry errors are surfaced, never silently ignored or guessed.
5. **Honest status.** Unimplemented functionality is never marked complete; known
   limitations are tracked explicitly (this repository inherits SolidCraft's
   known-failing test gate and adds product-level tracking).
6. **The repository is the source of truth**, not any conversation: decisions live in
   ADRs, state in status documents, history in handoffs
   (`docs/development/`).

## Scope boundaries

- **In:** solid parametric modeling, sketching, multi-body Part Studios, assemblies,
  drawings, STEP interchange, browser operation, local persistence — all on top of the
  existing SolidCraft engine.
- **Out (deferred, see ADR-0001):** cloud collaboration, real-time sync, PDM/version
  server, MCP-driven product features, CAM, mobile/native packaging, and a React
  frontend rewrite (the parked React/Three.js frontend from the original ForgeCAD
  repository remains a possible later option, never the starting bet).

## Success looks like

On this host, in a browser: open ForgeCAD, create a document with several Part
Studios, model a plate (sketch → extrude → fillet → holes → pattern), edit a
dimension and see the whole timeline recompute correctly, assemble two Part Studios,
export STEP, reopen the document later with everything intact — with the feel of a
personal Onshape rather than a research kernel demo.