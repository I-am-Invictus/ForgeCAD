# Document architecture — mapping SolidCraft onto an Onshape-style model

**Date:** 2026-12-08 · **Baseline commit:** `643b185a3f`
All claims below are from source code at that commit unless marked **UNVERIFIED**. File:line
citations refer to the repository.

---

## 1. The current SolidCraft model

### 1.1 What a "design" is

A **design is a single `Document`** — the top-level and only modeling container. There is no
separate design type; `crates/doc/src/document.rs:6530` defines `Document`, and the project's own
glossary says: *"design — The model that is open in SolidCraft: its timeline, components, bodies,
sketches, parameters and settings. A design is saved as a design file. Don't use: document, doc,
project, file (for the model itself), part."* (`docs/book/src/reference/glossary.md:361-372`).

One design file contains (`document.rs:6530-6731`):

- `params: Vec<Param>` — parameters and expressions;
- `features: Vec<Feature>` — **the one feature timeline**, plus `marker: Option<usize>` (rollback);
- `components: Vec<Component>` + `occurrences: Vec<Occurrence>` — the design tree;
- `assembly: joints::Assembly` — joints, motion links, contact sets, motion studies, exploded views;
- `parts: BTreeMap<u64, StandardPart>`, `links: BTreeMap<u64, DesignLink>` — hardware parts and
  **external design references**;
- `configs`, materials/appearances, visibility, named views, notes, welds, canvas/point-cloud refs,
  plugin data;
- `drawings: Vec<Arc<Drawing>>` — drawings may live inside the design and/or in their own `.scdwg`
  files (`document.rs:6726-6731`, `crates/engine/src/lib.rs:1257-1260`).

It does **not** contain other designs; other designs are referenced by path (`DesignLink`,
`Drawing::Source`).

### 1.2 One timeline per design — multiple independent histories: NO

- The timeline is a flat `Vec<Feature>` evaluated in a single sequential pass
  (`crates/doc/src/eval.rs:8622`, `Model::evaluate` at `eval.rs:8833`), with fingerprint-chained
  incremental evaluation (unchanged features restored from cache).
- Features are *grouped* by component via `Feature.component` (`document.rs:5971-5973`), but
  grouping does not partition evaluation. `TimelineGroup` folders "do not affect evaluation order"
  (`document.rs:6679-6681`). `Component::history_hidden` hides features from the UI but
  "the features still rebuild" (`document.rs:4566-4570`).
- There is no `FeatureTimeline` type and no second history anywhere in `crates/doc`/`crates/engine`.

**Therefore: one design = one shared ordered history.** The closest SolidCraft gets to "independent
histories" is *separate designs* linked together.

### 1.3 Components and occurrences (the assembly layer)

`crates/doc/src/assembly.rs:1-9`: the root component (id 0) is the design; every other component
lives in a parent through occurrences with rigid transforms; a component's sketches/features are
authored in its own frame (origin) and placed in the world through occurrence transforms.

Joints (`crates/doc/src/joints.rs`): 13 joint kinds (Rigid, Revolute, Slider, Cylindrical, PinSlot,
Planar, Ball, Parallel, Perpendicular, Angle, PointOnPlane, PointOnLine, LineOnPlane) plus an
Onshape-style **constraint UX layer** (Mate, Flush, Distance, Concentric, Insert, … —
`joints.rs:745-766`: "the joint itself is an ordinary joint of the kind the rule needs; the solver
never reads this"). Motion links (gears/racks/screws), cams, contact sets, motion studies, and a
real multibody dynamics crate (`crates/dynamics`).

**Joints are between occurrences within one design**: `JointOrigin.occurrence` is a `u64` into
*this* document's occurrences (`joints.rs:587-598`). There is no cross-design occurrence reference.
The only cross-design motion mechanism is the **flexible linked occurrence**: a linked design's own
joints are re-created "as joints of this design too, on that occurrence's own copy of the design's
parts" (`document.rs:6436-6444`, `crates/doc/src/joints_placed.rs:46-64`); a rigid linked occurrence
"shows the saved pose and moves as one body".

### 1.4 Cross-design references: `DesignLink` — snapshot + explicit update

- `Document.links: BTreeMap<u64, DesignLink>` (`document.rs:6615-6617`).
- `DesignLink` (`document.rs:6334-6392`): source `path` (relative to the linking design's folder
  once saved; whole in memory — `crates/engine/src/cmd/design_link.rs:1-9`), the `Import` feature
  holding the linked bodies, optional configuration row + parameter overrides, inherited
  body properties, `file_sha256` fingerprint (`content-v1:` SHA-256 of the source's authored parts
  or whole-file SHA-256), and an optional `LinkTree` keeping the source's component structure
  ("a linked assembly is a subassembly here").
- **The geometry is not live.** `component.insert_design`
  (`crates/engine/src/cmd/component_link.rs:3728-3730`) reads the source file, evaluates its whole
  timeline in a scratch `Session`, and embeds the resulting bodies as an `Import` feature (STEP text
  or B-rep records kept in the design, so it reopens without the original). Cycle-checked
  (`LinkCycle`, `component_link.rs:1803-1823, 3791-3804`).
- `component.update_links` (`component_link.rs:4530-4533`) re-reads linked designs, replaces changed
  Import content, realigns body/face names, preserves local overrides. UI auto-refresh on tab return
  via `Documents::link_stamps` (`crates/ui-egui/src/documents.rs:300-304`).
- `component.extract` (`component_extract.rs:1150-1152`) goes the other way: takes a component out
  into its own design file, **keeping the component's feature history** in the new design
  (`part_design`, `:690-702`).
- Cross-design dependency search is a folder scan of link lists (`where_used`,
  `crates/engine/src/schema/where_used.rs:26-30`), not a registry.

**Runtime proof (this assessment):** in the live browser app, design A (box 30×20×10) was saved as
`/opfs/part-a.sc`; design B inserted it with `component.insert_design` (body appeared, volume
6000 mm³; `component.links` reported the link, `found: true`); A was edited to 40×20×10 and saved
(volume 8000); B still showed 6000 (**snapshot semantics confirmed**); `component.update_links`
then returned `updated: ["part-a"]` and B's body became 8000. **External references are persistent
and updateable — but snapshot + explicit update, not live.**

### 1.5 Identifiers and persistent topology

- **Within a design:** plain `u64` counters (`Document::next_id`, `document.rs:6580`; ids never
  rewound). Persistent face/edge names are *history-driven*: names say what made the face
  (`F2:top`, `F5:blend(<edge>)`, `F3:inner(<face>)`, pattern copies `@F7.2`, split pieces
  `#[…]`; edges are `<faceA>|<faceB>`) — `crates/doc/src/persistent_name.rs:1-40`,
  `naming.rs:1-16`, `lineage.rs`, `history_names.rs`. Unresolvable references **fail loudly**, never
  guess. Kernel-side provenance: `FaceSource` values in `crates/kernel-api/src/face_sources.rs`
  (recent merge #28086). Face anchors for sketch-on-face attachments: `face_anchor.rs:16-33`.
- **Across designs:** no shared identity space. References work by path + fingerprint, body names
  (`DesignLink::source_names`, `Feature::link_faces`, `document.rs:6044-6048`), and imported-face
  certificates keyed by payload hash (`FaceSource::Imported { payload_sha256 }`).

### 1.6 File format

- `.sc` = ZIP container (`container.json` `solidcraft-container/1` + `document.json`
  `solidcraft/N` + content-addressed `blobs/` + `cache/` model) — `docs/design-container.md`;
  plain `.json` also fully supported; `.scprt`/`.scasm` are labels, same bytes
  (`crates/io/src/lib.rs:329-344`).
- Versioned stepwise migrations (21 hand-written steps + folded `v23/…v80/` folders + `pending/`);
  current format computed as 81 while pending changes exist (`crates/doc/src/format.rs`,
  `crates/format/src/lib.rs:116-119`). Newer files open tolerantly; unknown fields kept.
- Drawings are a separate family `solidcraft-drawing/N`, extension `.scdwg`.
- Limits: 256 MiB design default, ≤10 000 entries, no ZIP64 (`design-container.md:63-74`).

### 1.7 No multi-design document exists

- `Session` holds exactly one `Document` + one `Model` (`crates/engine/src/lib.rs:1221-1225`);
  every engine command runs against `&mut Session`.
- Multiple open designs exist only as **UI tabs** (`crates/ui-egui/src/documents.rs:272-278`).
- "workspace" elsewhere means UI workspaces (Render/Drawing/panel/ribbon tabs), never a document
  container. `docs/design-container.md` is about the *file* container, not a multi-design one.
- The closest multi-design constructs are `Drawing::sources` (up to 64 designs by path,
  `crates/doc/src/drawing.rs:123-124, 307-319`) and `DesignLink`.

---

## 2. Target model vs current model

| Onshape target | SolidCraft today |
|---|---|
| Document container | **Does not exist**; `Document` *is* the design; tabs are UI-only |
| Part Studio: own origin, own history | **Component**: own origin/frame, owns sketches/features/bodies — but **shares the design's single timeline** |
| Several Part Studios per document | Several components, one shared history; independent histories require separate designs |
| Assembly using Part Studios as components | Components + occurrences + joints in one design; cross-design = `DesignLink` (snapshot + Update Links) |
| Drawings from parts/assemblies | First-class; a drawing draws up to 64 designs by path |
| Live external references | **Not live** — snapshot + explicit update, fingerprint-tracked, cycle-checked |
| Persistent topology across designs | Strong within a design; across designs only body names + payload hashes |

---

## 3. Approaches compared

### A. One SolidCraft design per Part Studio + a workspace layer grouping designs

**How:** keep `Document`/`Session`/timeline exactly as they are; add a thin layer above: a workspace
file (new `solidcraft_format` family, e.g. a ZIP with N `document.json` parts, or a folder +
manifest of relative paths), a workspace tree UI replacing/augmenting the flat tab list, and
workspace-aware command resolution. Cross-references use the existing `DesignLink` (assembly inserts
a Part Studio design by path; drawings already draw external designs by path).

**Advantages**
- `crates/doc` and the kernel/eval engine need **zero changes**; independent histories, undo,
  rollback and persistent naming come for free per Part Studio.
- Reuses proven mechanisms: `insert_design`, `update_links`, `where_used`, drawing external sources,
  link-path relativity ("a folder of designs can move together").
- Matches SolidCraft's grain; a fork can ship it additively.
- Runtime-verified today: insert + update between two saved designs works in the live app (§1.4).

**Disadvantages**
- **No live cross-design references**: editing a Part Studio does not update an assembly until
  someone runs Update Links (Onshape is live). This is the single biggest semantic gap.
- The workspace layer is genuinely new code: container format, workspace-aware commands, tree UI,
  save/open semantics, recovery integration.
- Per-design files mean more files to manage; "one document" UX must be built (tabs already help).
- Cross-design joints don't exist; only flexible linked occurrences give motion (§1.3).

**Migration cost:** low for `crates/doc`; **moderate-to-high** at engine/UI layer (new format family
+ workspace commands + UI tree). No invasive rewrites.

### B. Modify the document model to support multiple Part Studios natively

**How:** `Document` grows a list of Part Studio histories (each with its own `Vec<Feature>` +
marker), evaluation walks them, undo/rollback/format/persistent-naming all learn about the split.

**Advantages**
- Closest to Onshape semantics in one file: live references between Part Studios become possible in
  one identity space; one undo stack per document is natural.

**Disadvantages**
- **Highly invasive**: `Document`, `eval.rs` (32 k lines), undo snapshots, format migrations,
  naming/lineage, recovery and the format-pending machinery all assume one timeline. This is a
  rewrite of the working core — explicitly discouraged by the project's own rules and by good
  engineering practice.
- Every existing design file needs a migration; every test corpus assumes the current shape.
- Risk of regressing the strongest part of the codebase (the tested timeline/eval engine).

**Migration cost:** **high**; multi-month, high-regression-risk effort. Not recommended as a fork
baseline change.

### C. Use the existing component model to represent Part Studios within a single design

**How:** each "Part Studio" is a component of one design; the "assembly" is occurrences of those
components in the same design.

**Advantages**
- Zero new code; one file; components already have own origins/frames; joints/mates work directly
  between them (same-design joints are the supported case).

**Disadvantages**
- **Histories are not independent**: one shared `Vec<Feature>`, one rollback marker, one timeline UI
  (folders are cosmetic). Editing one Part Studio's feature interleaves recomputation with the
  others' in a single timeline — not Onshape's model, and rollback can't be per-Part-Studio.
- A "document" of several Part Studios then *is* one design; there is no separate assembly level
  beyond occurrences (acceptable, but it conflates part and assembly roles).
- Cross-design reuse still needs `DesignLink` anyway, so you pay A's gap without A's independence.

**Migration cost:** lowest code cost, **wrong semantics** for the stated product vision.

### Recommendation

**Approach A**, implemented as an application-level workspace layer, with `DesignLink` as the
cross-reference mechanism. It preserves the engine, ships incrementally, and its core mechanics are
runtime-verified. Accept snapshot + explicit-update semantics initially; treat *live* cross-design
references as a separate, later, ADR-level subsystem (it needs persistent cross-design topology
identity, which does not exist today). If the product later demands true Onshape live semantics,
approach B becomes the only path — budget it as a major project, not a fork tweak.

---

## 4. Cross-design assembly reference findings (summary)

1. **Can an assembly instance geometry from another design?** Yes — `component.insert_design`
   creates a component + occurrence holding the source's evaluated bodies (§1.4, runtime-proven).
2. **Can components reference external design files?** Yes — `DesignLink.path`, relative once saved.
3. **Are external references persistent and updateable?** Yes — fingerprinted, `update_links`
   replaces changed content, names realigned; **but snapshot semantics** (not live).
4. **Can a design be loaded and used as a component in another design?** Yes (same mechanism;
   also `?open`/`doc.open` opens any design; STEP opens as a new design too).
5. **References/identifiers across designs:** path + SHA-256 + body names + imported-face payload
   hashes; no shared id space; no cross-design persistent topology.
6. **Joints across designs:** not directly; only via flexible linked occurrences (source design's
   joints re-created in the linking design).

## 5. Unresolved questions / UNVERIFIED

- The exact UI command performing "paste a linked design" (`docs/linked-design-paste.md`) was not
  traced end-to-end (engine mechanism is `insert_design` with `reuse`).
- Whether drawing *external* sources auto-refresh on update was not traced (`Updates::Automatic/
  Deferred` exists at `drawing.rs:141-150`).
- Live cross-design references: confirmed absent; no design for them exists in the repo.
- Current `FORMAT` value (81) is computed from folder counts, not observed at runtime.