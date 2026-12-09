# Workspace architecture — the Document layer over SolidCraft designs

- **Date:** 2026-12-08 · **Baseline commit:** `26ac4f67ea`
- **Status:** design only — no implementation code in this phase.
- **Governs:** milestone M2 of `docs/product/ROADMAP.md` ("Workspace / document layer"),
  decision 5 of `docs/architecture/ADR/ADR-0001-solidcraft-foundation.md` (one SolidCraft
  design per Part Studio + a workspace layer).
- **Builds on:** `docs/assessment/DOCUMENT_ARCHITECTURE.md` (Approach A), which was written
  at baseline `643b185a3f`. Every mechanism it describes was re-verified at `26ac4f67ea`;
  citations below are to `26ac4f67ea` unless marked otherwise. Where the assessment and this
  document disagree, this document wins (it is newer and source-verified).

All facts marked **[EXISTING]** were read in source at this commit. Everything marked
**[PROPOSED]** is new design; nothing in it exists yet.

---

## 1. Terminology

SolidCraft's glossary fixes "design" as the model that is open in the app and forbids using
"document" for anything else (`docs/book/src/reference/glossary.md:361-372`: *"A design is
saved as a design file. Don't use: document, doc, project, file (for the model itself),
part."*). The product's Onshape-style "Document" therefore gets its own name in this design:
**Workspace**. The mapping is fixed from here on:

| Product term (Onshape-shaped) | SolidCraft mechanism | Saved as |
|---|---|---|
| **Workspace** (the product's "Document") | **[PROPOSED]** `Workspace` — a manifest grouping member files | one `.scwks` file **[PROPOSED]** |
| **Part Studio** | one SolidCraft **design** (`Document`) | one `.sc`/`.scprt` design file **[EXISTING]** |
| **Assembly** | one SolidCraft design used as an assembly (components, occurrences, joints) | one `.scasm` design file (label only; same bytes as `.sc`) **[EXISTING]** |
| **Drawing** | one SolidCraft drawing in its own file | one `.scdwg` file **[EXISTING]** |
| Body / feature / sketch / joint | unchanged — inside a design | unchanged **[EXISTING]** |

A Part Studio's required properties map onto existing design properties with no new code:

- *Its own independent design, feature history and rollback state* — a design **is** one
  ordered timeline with one rollback marker: `Document.features: Vec<Feature>` +
  `marker: Option<usize>` (`crates/doc/src/document.rs:6598-6602`). Independent histories
  across Part Studios exist exactly when each Part Studio is its own design
  (assessment §1.2: one design = one shared ordered history; no second timeline exists).
- *Its own origin and reference geometry* — every design has a root component (id 0, the
  design itself, never stored; `crates/doc/src/document.rs:4564-4565`) whose frame is the
  origin; sketches attach to principal planes and faces within it.
- *Multiple bodies sharing one feature history* — bodies are made by features of one design
  (`Feature.component` groups features by component, `document.rs:5995-5997`); components
  inside one design share that design's single timeline (`document.rs:4564-4598`).
- *Independent save/load* — each design file saves and opens on its own
  (`file.save`/`doc.open`, `crates/engine/src/cmd/file.rs:68-186`).
- *Stable identity within its parent document* — **[PROPOSED]**: a random `u64` member id in
  the workspace manifest (§4.2), reusing the repo's existing id machinery
  (`crates/doc/src/ids.rs:83-130`).

---

## 2. What exists today (verified at `26ac4f67ea`)

This section is the factual base for every decision below. Citations are file:line.

### 2.1 One design, one session, tabs in the UI only

- `Session` is "an editing session on one design" (`crates/engine/src/lib.rs:1167`): it holds
  exactly one `doc: Arc<Document>` (`lib.rs:1225`), one `model: Model` (`:1226`), the undo/redo
  stacks (`:1227-1228`), the design's file `path: Option<String>` (`:1284`) and a per-open
  identity `document_id` (`:1349`, minted by `solidcraft_doc::ids::new_document_id()`,
  `crates/doc/src/ids.rs:52-57`).
- Several open designs exist only as UI tabs: `Documents` keeps `slots: Vec<Option<DocSlot>>`
  with `MAX_OPEN = 32` (`crates/ui-egui/src/documents.rs:37, 274-342`); each `DocSlot` parks a
  whole `Session` including its undo history, camera, autosaver and link stamps
  (`documents.rs:40-74`). Switching tabs swaps full state in and out (`documents.rs:852-908`).
- The engine itself answers `document.list`/`document.activate`/`document.close` with "its one
  design"; the window answers them for every tab and the engine handlers are never reached from
  the window (`crates/engine/src/cmd/documents.rs:1-4`). **This engine-headless / window-orchestrated
  split is the established pattern the workspace layer reuses** (§5.3).

### 2.2 Cross-design references: `DesignLink` — snapshot + explicit update

- `Document.links: BTreeMap<u64, DesignLink>` keyed by component id (`document.rs:6639-6641`).
- `DesignLink` (`document.rs:6358-6416`) records: the source `path` (whole in memory, relative
  to the linking design's folder once saved — `crates/engine/src/cmd/design_link.rs:1-9`), the
  `Import` feature holding the linked bodies (`feature: u64`, `:6366-6367`), an optional
  configuration row + parameter overrides (`:6368-6381`), inherited body properties
  (`:6382-6385`), raw source body names `source_names` (`:6386-6389`), inherited metadata
  (`:6390-6395`), the fingerprint `file_sha256` (`:6399-6404`), and an optional `LinkTree`
  (`:6410-6415`, struct at `:6448-6479`) mapping the source's component/occurrence ids to this
  design's ids so identities survive updates.
- `component.insert_design` (`crates/engine/src/cmd/component_link.rs:84-110` spec,
  `:4026-4359` handler) reads the source file, evaluates its whole timeline **in its own
  Session** (`evaluate_parsed_design`, `component_link.rs:2622-2710`), and embeds the resulting
  bodies as an `Import` feature — STEP text or B-rep records kept in the design so it reopens
  without the original (`FeatureKind::Import`, `document.rs:3990-4011`). Cycles are refused
  (`EngineError::LinkCycle`, `component_link.rs:4090-4100`; walk in
  `crates/engine/src/cmd/design_link.rs:487-489`). With `structure: true` the source's component
  tree is mirrored (`LinkTree`), and `flexible: true` brings its joints
  (`crates/ui-egui/src/linked_source.rs:13-20` documents the UI options).
- `component.update_links` (`component_link.rs:111-123` spec, `:4822+` handler) re-reads linked
  designs, replaces changed `Import` content, realigns body/face names, preserves local
  overrides; one undo step. Change detection compares the source's SHA-256 against the link's
  kept `file_sha256` (`component_link.rs:342-362` `link_file_problem`, `:7487-7492`); new links
  fingerprint the design's authored content (`content-v1:` prefix,
  `crates/io/src/design.rs:1203` `design_content_sha256`, `component_link.rs:2013-2077`).
- Face references follow through updates: `Feature::link_faces` records the names the source
  design gave its faces, "so a joint on a linked face stays on that face" through Update Links
  (#3330; `document.rs:6068-6072`, set at `component_link.rs:4293`, refreshed at `:4785`).
- The assessment runtime-proved this cycle live (box 30×20×10 inserted → source edited to
  40×20×10 → dependent still 6000 mm³ → `update_links` → 8000 mm³; assessment §1.4).
  **Snapshot + explicit update, not live** — this is the accepted semantics (ADR-0001
  decision 5; live references are deferred to a later ADR-level subsystem).
- Dependency search across designs is a folder scan reading only each design's link list
  (`inspect.where_used`, `crates/engine/src/cmd/where_used.rs:1-13, 132-229`; caps at
  10 000 designs / 32 folder depth, `crates/engine/src/schema/where_used.rs:12-23`).
  `assembly.propagate` walks dependents and updates them **in their own sessions**
  (`where_used.rs:425-446`), `dry_run` defaults to **true** (`:552-556`), and it refuses designs
  open in the caller's session or locked by another tab/app (`refusal`, `:399-410`).
- `component.extract` (`crates/engine/src/cmd/component_extract.rs:1152-1276`) goes the other
  way: takes a component out into its own design file, keeping its feature history, and links
  it back.

### 2.3 Drawings already reference designs by path

`Drawing::sources: Vec<Source>` (`crates/doc/src/drawing.rs:167-168`): up to `MAX_SOURCES = 64`
designs (`:124`), each either the drawing's own design (no path) or another design file by
`path: Option<String>` — relative to the drawing file's folder, **no fingerprint**
(`Source`, `:311-319`; "What a design was when the drawing last saw it is not saved here",
`:1-11`). `Updates::Automatic` (default) vs `Deferred` controls whether views follow source
changes (`:141-150`). Drawings can also live in their own `.scdwg` files, tracked by
`Session::drawing_files` (`crates/engine/src/lib.rs:1258-1261`;
`crates/engine/src/cmd/drawing_file.rs`).

### 2.4 Undo/redo is per design session, in memory

`Snapshot` holds a whole-document `Arc` handle plus editor state and a `part` discriminator
(model vs drawing) (`crates/engine/src/lib.rs:743-775`); one snapshot per outermost undoable
command (`:5134`), stacks trimmed to `MAX_UNDO = 200` (`:2044-2050`). `edit.undo`/`edit.redo`
pick the latest step of the current part (`crates/engine/src/cmd/edit.rs:381-402`). Nothing
serializes undo state; a parked tab's stack travels with its `DocSlot` (`documents.rs:1-4`).

### 2.5 Persistence: atomic saves, per-design autosave, recovery

- Saves are atomic: temp file + rename with a `.bak` backup
  (`crates/io/src/safe_write.rs:516-518`); in the browser one OPFS write is already atomic
  (`safe_write.rs:529-530`). A whole-folder atomic variant exists too
  (`write_files_atomic`, `safe_write.rs:537-625`).
- `.sc` files are ZIP containers: `container.json` (`solidcraft-container/1`) + `document.json`
  (`solidcraft/N`) + content-addressed `blobs/<sha256>.<ext>` + optional `cache/`
  (`docs/design-container.md`; writer `crates/io/src/design.rs:371-380`; blob naming
  `crates/format/src/container.rs:265`; hash verified on read, `:506-531`). Limits: 10 000
  entries, bounded expansion, 256 MiB default design (`crates/io/src/design.rs:38, 127-138`;
  `docs/design-container.md:63-74`).
- File kind is detected by ZIP magic + `container.json` `content` discriminator, independent of
  the extension (`crates/io/src/lib.rs:2477-2494`; `crates/io/src/design/drawing.rs:47-72`).
  **Unknown content kinds are refused today**: "it holds {other}, which this version doesn't
  know: update SolidCraft to open it" (`drawing.rs:70-72`) — a workspace container must extend
  this (§5.2).
- Autosave + crash recovery are **per open design**: each tab has an `Autosaver`
  (`crates/engine/src/recovery.rs:492-511`; parked in `DocSlot.autosave`,
  `crates/ui-egui/src/documents.rs:42`), default interval 5 minutes
  (`crates/ui-egui/src/lib.rs:1635`), entries `<id>.sc` + `<id>.json` + `.lock` written
  atomically, offered again after a crash (`recovery.rs:1-8`). On web they live in OPFS
  (`apps/solidcraft-web/src/files.rs:32-39`).

### 2.6 Format families and the pending-change machinery

Every versioned file kind is a **family**: a prefix, a version, and stepwise JSON upgrade
steps (`crates/format/src/lib.rs:83-101`). Two families exist: designs (`solidcraft/N`,
`crates/doc/src/format.rs:294-302`, hand-written steps 1–22 + folded `v23/`…`v83/` folders) and
drawings (`solidcraft-drawing/N`, `format.rs:306-314`, folded `v2/`…`v20/` under
`crates/doc/src/drawing/format/`). `FORMAT = FORMATS.current()` is computed, not stored
(`format.rs:275-276`; `crates/format/src/lib.rs:116-118`). Version folders are generated at
build time from contiguous `v<N>/` numbering (`crates/doc/build.rs:13-14`;
`crates/format/src/build.rs:45-78`); changes land one file per change in `pending/` and are
folded into the next `v<N>/` by `scripts/fold-format-pending.sh` (rules:
`crates/doc/src/format/pending/README.md`; merge test `scripts/test-format-pending.sh`, gated
in CI via `xtask/src/ci.rs:35-60` `PATH_GATES`). Upgrade order is pending (listed in the file)
→ hand → folded (`crates/format/src/lib.rs:243-269`). Newer files open tolerantly through the
salvage mechanism (`crates/doc/src/newer_file.rs:1-23`). **The drawing family is the working
template for a third family** (§5.2).

### 2.7 The command system

Everything is a command: `CommandSpec` (`crates/engine/src/cmd/mod.rs:477-514`) registered in
`command_specs()` (`:760-762`), dispatched through `Session::execute(id, params)`
(`crates/engine/src/lib.rs:4782-4788`) identically from ribbon, dialog, script, CLI, control
channel, browser bridge and MCP. Commands carry input contracts and output schemas
(`crates/engine/src/schema/`; only `solid.hole` and `solid.loft` predate that rule,
`schema/unconverted.txt`), a `part` scope (Model/Drawing/Sketch/Any/Open, `cmd/mod.rs:467-475`),
and an undoable flag. New commands need a locale label (`cmd.<id>`) and help text
(`.agents/skills/solidcraft-commands/SKILL.md`). The browser bridge
`window.solidcraft.execute` calls the same `engine.execute` path
(`apps/solidcraft-web/src/api.rs:44-89`, esp. `:61-66`).

### 2.8 Layering and gates

Crate layers are declared in `xtask/src/layers.rs:97-104`: `doc` L2 → `io` L3 → `engine` L4 →
`ui-egui` L5, with `format` as a Shared crate. A new crate must be registered there. The web
app stores designs in OPFS under **flat names only** (`design_save_route` rejects `/` in an
OPFS name, `apps/solidcraft-web/src/disk.rs:48-56`) or on the user's disk through File System
Access handles kept in IndexedDB (`disk.rs:1-8, 59-67`).

### 2.9 What does not exist

- No multi-design container, no "workspace" as a document grouping: greps for
  "part studio"/"partstudio" find nothing; "workspace" hits are UI workspaces (Render/Drawing
  pages, plugin workspaces) and joint-solving scratch structs only.
- No live cross-design references; no persistent cross-design topology identity (assessment
  §1.5; `crates/doc/src/ids.rs:3-4`: designs "keep their numbered ids until they move over
  too (#626 Phase 3)").
- No workspace file format doc exists yet: `docs/rfcs/` and `docs/design/` have none; the
  decision is explicitly open (ADR-0001 "Known limitations" 1; ROADMAP M2).

---

## 3. Target architecture

### 3.1 The shape

```text
┌─────────────────────────────────────────────────────────────────────┐
│ Workspace  "Bracket project"  (one .scwks manifest file)            │
│                                                                     │
│  members (stable random ids, display names, kinds, relative paths)  │
│  ┌────────────────────────────┐                                     │
│  │ Part Studios               │                                     │
│  │  · Bracket        → .sc    │── independent design: own timeline, │
│  │  · Plate          → .sc    │   own undo, own autosave, own file  │
│  ├────────────────────────────┤                                     │
│  │ Assemblies                 │                                     │
│  │  · Assembly       → .scasm │── design whose components are       │
│  │                            │   DesignLinks to Part Studio files  │
│  ├────────────────────────────┤                                     │
│  │ Drawings                   │                                     │
│  │  · Drawing 1      → .scdwg │── drawing file whose sources point  │
│  │                            │   at member design files by path    │
│  └────────────────────────────┘                                     │
└─────────────────────────────────────────────────────────────────────┘
```

Rules that fall out of the existing model:

1. **Every member is an ordinary SolidCraft file.** Part Studios and Assemblies are designs
   (`.sc`/`.scprt`/`.scasm` — the latter two are labels on the same bytes,
   `crates/io/src/lib.rs:351-357`); Drawings are `.scdwg` files. Nothing about a member is a
   new file kind.
2. **The workspace is a manifest, not a container of designs.** It stores member identities,
   names, kinds and paths — never geometry. Designs stay independent files, so their existing
   save, autosave, recovery, undo and format machinery applies unchanged (ROADMAP M2:
   "no changes to `crates/doc`, kernel or eval engine").
3. **Cross-member references use `DesignLink` exactly as today** (§2.2): the Assembly design
   inserts Part Studio designs by path; snapshot + explicit update semantics; the workspace
   layer adds visibility and orchestration, not a new reference mechanism.
4. **One `Session` per open member, unchanged.** The workspace is UI/app state above `Documents`
   (tabs), never inside `Session`.

### 3.2 Crate and layer placement [PROPOSED]

```text
L0 geom ──┐
Shared format ──┤
               ▼
        crates/workspace   (L2, new crate "solidcraft-workspace":
               │            Workspace/Member data model, ids, format family)
               ▼
L3 io     (adds: .scwks extension, container read/write, FormatSpec row,
               │  container_kind/file_kind extension)
               ▼
L4 engine (adds: cmd/workspace.rs — workspace.* commands, stateless file ops)
               ▼
L5 ui-egui(adds: workspace state above Documents, tree panel, badges,
                   start-page and context-menu entries)
               ▼
apps      (unchanged except file-dialog extension lists, which read the
           format registry)
```

- **New crate `crates/workspace`** (package `solidcraft-workspace`), registered as
  `Class::Layer(2)` in `xtask/src/layers.rs` next to `doc` (`layers.rs:97`). It depends only on
  `solidcraft-geom` (for the id machinery, `crates/doc/src/ids.rs` re-exports
  `solidcraft_geom::ids`) and `solidcraft-format` (Shared) — **not** on `doc`, `io` or `engine`.
  This keeps the most tested crate (`doc`) untouched, as ROADMAP M2 requires.
- Why a new crate instead of a module in `crates/doc`: the glossary reserves "document" for
  the design (`glossary.md:361-372`), `doc` is the crate the fork must not change
  (ROADMAP M2), and the workspace model has no business knowing about features, kernels or
  evaluation. The drawing family precedent shows a format family living cleanly beside the
  design family (`crates/doc/src/format.rs:304-314`).
- `crates/io` gains the container read/write (it already owns design and drawing containers and
  the atomic-write machinery); `crates/engine` gains the commands; `crates/ui-egui` gains the
  UX. Each follows an existing in-crate pattern (§5).

### 3.3 The data model [PROPOSED]

```rust
// crates/workspace/src/lib.rs (proposed)

/// A workspace: the product's "Document" — a manifest grouping the designs
/// and drawings of one project. It holds no geometry; every member is a
/// file of its own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    /// "solidcraft-workspace/N", written by the family machinery.
    pub format: String,
    /// Pending change names while the build writes an unreleased format
    /// (same rule as `Document::format_pending`, document.rs:6571-6574).
    pub format_pending: Vec<String>,
    /// Stable identity of this workspace, kept across Save As and moves
    /// (minted like `ids::new_document_id`, ids.rs:52-57, but saved).
    pub id: String,
    pub name: String,
    /// Members in display order; ids are stable for a member's life.
    pub members: Vec<Member>,
    /// The member id shown last when the workspace was saved.
    pub active: Option<u64>,
    /// Design properties, the same free-form map designs use
    /// (`solidcraft_doc::Metadata` is a bounded map, metadata.rs:164-167;
    ///  the workspace crate keeps its own small copy of that shape to
    ///  stay independent of `doc`).
    pub metadata: Metadata,
}

/// One file a workspace groups.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Member {
    /// Random nonzero u64 from an `IdSource` (ids.rs:83-130): stable
    /// within the workspace, never reused, never 0 (0 = a design's root).
    pub id: u64,
    pub kind: MemberKind,
    /// Display name inside the workspace. Deliberately not synced with the
    /// design's own `name` field: renaming a member never rewrites a file
    /// (§4.4).
    pub name: String,
    /// The member's file: whole in memory (as `DesignLink::path` is,
    /// design_link.rs:1-9); relative to the workspace file's folder in a
    /// saved file; `None` while the member has no file yet.
    pub path: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemberKind {
    /// A design used for parts: its own timeline, bodies, origin.
    PartStudio,
    /// A design used to bring parts together: components, occurrences,
    /// joints; its parts arrive as DesignLinks.
    Assembly,
    /// A `.scdwg` drawing file.
    Drawing,
}
```

Design notes:

- **Ids.** Member ids are random `u64`s from the repo's existing `IdSource` (splitmix64,
  collision-checked, "0 is never one", `crates/doc/src/ids.rs:1-14, 83-130`) — the same scheme
  drawings already use for their object ids (`crates/doc/src/drawing.rs:788-792`). The
  workspace's own `id` is a saved string identity (like `Session::document_id` but persisted).
  Nothing in this scheme collides with design-internal `next_id` counters, which stay
  design-local (`document.rs:6603-6604, 7092-7097`).
- **Paths.** `Member::path` follows the `DesignLink::path` convention exactly: whole in memory,
  relative (with `/` separators) to the workspace file's folder once saved, rebased on Save As
  by the one rule every link already follows (`design_link.rs:177-179, 207-211` `rebase`/`filed`;
  resolution `:153-160`). v1 only *creates* flat same-folder names (§5.4), but the field keeps
  `/` paths legal so a later subfolder layout needs no format change.
- **Serialization** is plain serde JSON inside the container, like `document.json` and
  `drawing.json`; pretty layout reuses `solidcraft_doc::json_layout` conventions at the io layer
  if desired (cosmetic).
- **Limits [PROPOSED]:** `MAX_MEMBERS = 1000` (mirrors `MAX_DRAWINGS`, `drawing.rs:122`),
  member names ≤ 256 bytes (mirrors `MAX_NAME_BYTES`, `drawing.rs:128`), manifest ≤ 1 MiB.
  Hostile input is validated on read (control characters, duplicate ids, unknown kinds →
  clear errors, never panics; the crash-safety rule applies to every new command).

### 3.4 The file format [PROPOSED]: `.scwks`

A ZIP container in the established shape, one JSON part in place of `document.json`, exactly
mirroring how the drawing container works (`crates/io/src/design/drawing.rs:75-82`):

```text
bracket.scwks  (ZIP, detected by PK magic like every container, design-container.md:3-4)
├── container.json   {"format": "solidcraft-container/1", "content": "workspace"}
└── workspace.json   {"format": "solidcraft-workspace/1", "id": …, "members": […]}
```

- **New format family** `solidcraft-workspace/N`: a `WORKSPACE: Family<'static>` const beside
  `DESIGN`/`DRAWING` (`crates/doc/src/format.rs:294-314` is the pattern), its own
  `crates/workspace/src/format/` folder with `pending/` + README, generated by the workspace
  crate's `build.rs` through the same `solidcraft_format::build::lists` generator
  (`crates/doc/build.rs:13-29`; contiguous-numbering rule `crates/format/src/build.rs:56-60`).
  First format is 1; the first format change lands in `pending/` and folds to `v2/` — the
  drawing family's exact history (`format.rs:304-305`).
- **Detection** extends `container_kind`/`file_kind` (`crates/io/src/design/drawing.rs:47-72`)
  with `"workspace"` content; today that spot refuses unknown content (`:70-72`), so this is a
  small additive branch, and `read_design` keeps refusing workspace files the way it refuses
  drawings (`crates/io/src/design.rs:1253-1255`).
- **Extension** `.scwks` (`WORKSPACE_EXT` beside `DRAWING_EXT`, `crates/io/src/lib.rs:383`) +
  a `FormatSpec` row in the format registry (`crates/io/src/formats.rs:279-295`), which the
  file dialogs, pickers and `doc.open` dispatch already read (`formats.rs:1-2, 276-278`). The
  `Role` enum there has only `Design`/`Artifact` (`formats.rs:12-15`); v1 reuses `Role::Design`
  so every "design" affordance (recent files, picker ordering, `opens_design`) keeps working
  for workspaces; a dedicated role is a later refinement if the UI needs to tell them apart.
- **Write/read** functions `write_workspace`/`read_workspace` beside
  `write_drawing_container` (`design/drawing.rs:75-82`), saving atomically through
  `safe_write::write_atomic` (`safe_write.rs:516-518`) with the existing `.bak` rule.
- **No blobs in v1**: the manifest is tiny text. (Designs keep their own blobs inside their own
  containers; the workspace never copies them.)
- **Version independence**: a workspace file's `solidcraft-workspace/N` and each member's
  `solidcraft/N` evolve independently — the same two-axis design the container already uses
  ("container.json … document.json … let document migrations evolve without changing blob
  encodings", `docs/design-container.md:9-11`).

Why a manifest file and **not** designs embedded inside the `.scwks` (the alternative the
ROADMAP floats as "folder + manifest" vs "new format family"): embedded designs would break
four things that work today — `DesignLink` resolves members by *file path*
(`design_link.rs:153-160`), OPFS save routing requires flat *file* names
(`disk.rs:48-56`), atomic per-design saves and per-design recovery entries assume one file per
design (`recovery.rs:1-8`), and designs must stay openable on their own outside a workspace.
Embedding also forces nested blob handling and a new `Document`-without-path story
(`Document` has no path field; the location lives on `Session`, `lib.rs:1284`). The manifest
approach changes none of that. A folder-of-designs-without-a-manifest variant was also
rejected: it has no single identity to open, no atomic save point, and nothing to put in recent
files.

---

## 4. Answers to the design questions

### 4.1 How are multiple SolidCraft designs stored within one document?

They are **not** stored inside it. The workspace stores only the manifest (§3.3): each member
is an independent design file sitting beside the workspace file. "One document" is the set of
files named by one manifest plus the UI state that groups their tabs. This is the direct
consequence of keeping `crates/doc` untouched (ROADMAP M2) and of `Session`'s one-design
shape (§2.1).

### 4.2 How are designs independently loaded and unloaded?

Exactly as today, per member: `doc.open {path}` opens a design in a tab (`file.rs:68-103`);
tabs park whole `Session`s (`DocSlot`, `documents.rs:40-74`) and swap on switch
(`documents.rs:852-908`); closing a tab runs the existing dirty-check prompt
(`documents.rs:3151+`). The workspace adds: the tree lists members **without opening them**
(manifest read + file stats only — the start page already does off-thread existence checks so
"a stat of a slow or disconnected drive must not hold up the page", `home.rs:89-91`), and a
member opens on demand when picked. `MAX_OPEN = 32` tabs still bounds how many are open at
once (`documents.rs:37`).

### 4.3 How does the document identify the active Part Studio?

Two layers, mirroring today: the *shown* design is `app.session` — the active tab
(`documents.rs:274-278`; `document.activate` switches it, `cmd/documents.rs:30-37`). The
*saved* preference is `Workspace::active: Option<u64>` — the member id last shown, written on
workspace save and restored on open (the window re-activates that member's tab, opening it if
needed). Ids, not paths or names, carry this, so renames and moves never break it.

### 4.4 How are references between Part Studios represented?

With the existing `DesignLink`, unchanged (§2.2). A Part Studio B that needs geometry from
Part Studio A inserts A's design: `component.insert_design {path: "bracket.sc", …}` creates a
component + occurrence holding A's evaluated bodies, records the link (fingerprint, `LinkTree`
when `structure: true`), and embeds an `Import` feature so B reopens without A. Face-level
references follow through updates via `Feature::link_faces` (#3330, `document.rs:6068-6072`);
joints on linked faces stay on their faces.

**Member names are display-only.** Renaming a Part Studio in the tree renames the manifest
entry; it never rewrites the design's `Document::name` field or its file. This keeps three name
spaces (workspace name, member name, design name) from drifting into a sync problem, and means
a member can be renamed without touching a file that might be open elsewhere. The design's own
name is edited inside the design (`document.metadata` family of commands) as today.

### 4.5 How are deleted or renamed Part Studios handled?

- **Renamed member**: manifest-only change (§4.4); no file rewrite, no reference breakage —
  references name *files*, and file names change only through an explicit "rename file" action
  that rewrites the manifest paths (the `rebase` rule, `design_link.rs:177-179`).
- **Deleted member**: removal from the manifest is a confirmed UI action that closes the
  member's tab (existing dirty prompt) and leaves the file on disk unless the user also asks
  to delete it (v1: removal never deletes files — reversible by re-adding the path).
- **Deleted source file**: every dependent link already fails loudly: `component.links` reports
  the problem ("this design has no record of which design it read…"/"<file> changed…",
  `component_link.rs:342-362`), link resolution on open reports missing files
  (`resolve_design_links`, `file.rs:2513`), and the UI's folder-prompt machinery holds
  unreadable links back rather than guessing (`linked_source.rs:313-391`). The workspace tree
  surfaces the same state as a stale/broken badge (§6.3). Nothing silently substitutes
  geometry.
- **A member whose file is missing at workspace open**: the workspace opens with that member
  listed as missing (stat check, off-thread like `home.rs:698-731`); the rest loads normally.

### 4.6 How does document serialization preserve all contained designs?

It doesn't need to: the workspace serializes the manifest only (§3.4), and each design
serializes itself through its existing, versioned, tested format (`solidcraft/N`, migrations,
tolerant newer-file open — §2.6). "Save document" = save the manifest + ensure every member is
saved (each through its own atomic `file.save`; unsaved members prompt, `file.save_all`
already answers "saves every open design tab that has unsaved changes",
`crates/engine/src/cmd/file.rs:200-210`). A document is therefore as durable as its files, and
losing one member file loses one member, not the document.

### 4.7 How do undo/redo operations interact with document-level operations?

- **Design-level undo is untouched**: per-`Session` snapshot stacks (§2.4), one step per
  undoable command, part-scoped (model vs drawing). Editing a Part Studio undoes exactly as
  today, regardless of the workspace.
- **Workspace structural operations are file-level and immediate, not undo steps**: adding,
  removing, renaming or reordering members and saving the manifest change files, not any
  `Document`. They are confirmed in the UI (removal especially) and are not pushed onto any
  design's undo stack. Rationale: the design stacks are in-memory, per-session
  (`lib.rs:1227-1228`) and have no notion of files; bolting file operations into them would
  mean changing `crates/engine`'s core dispatch — exactly the invasiveness this design avoids.
  A window-level "undo workspace change" is a possible later refinement; it is not needed for
  the v1 workflow and is recorded as deferred.
- **Update Links remains one undo step per design** (existing: `update_links` is one command;
  the tab-return auto-refresh batches "all in one run, so they come in as one undo step",
  `linked_source.rs:309-312`).

### 4.8 How can future document versioning be introduced without redesigning the model?

The model is built for it:

- Members are addressed by **stable random ids** (§3.3), so any future reference (a derived
  part, a drawing view, a version snapshot) can name a member without paths.
- The manifest has its **own format family** with the pending/fold machinery and tolerant
  newer-file handling (§2.6, §3.4): new fields (e.g. a `history` section of saved document
  states, per-member notes, timestamps) arrive as `pending/` change files and upgrade old
  files stepwise — the exact mechanism designs and drawings already use.
- Designs keep their own version axis, so member formats can evolve independently.
- Because the workspace holds no geometry, a future "document version" can be implemented as
  snapshot files (copies of member files at a point in time, or a content-addressed store
  reusing the `blobs/` idea, `container.rs:265`) without touching the v1 manifest beyond one
  new optional field.

---

## 5. Cross-Part-Studio references: the update workflow

This is the most important section, because the honest semantics matter: **SolidCraft's
cross-design references are snapshots with explicit updates. They are not live.** The
assessment proved this at runtime (assessment §1.4) and the source confirms it: geometry
arrives as an embedded `Import` feature (`document.rs:3990-4011`) and only changes when
`component.update_links` re-reads the source (`component_link.rs:4822+`).

### 5.1 The intended workflow, mapped to mechanisms

**Source editing.** User edits a feature in Part Studio A (tab 1) and saves A.
*[EXISTING]* — ordinary design editing; A's timeline recomputes; A's file is saved atomically.
No notification machinery exists or is proposed: A's save does not push anything to B.

**Dependency detection.** Part Studio B and the Assembly hold `DesignLink`s to A's file.
*[EXISTING]* detection happens when a dependent is *queried or shown*:
- `component.links` stats each source and compares its SHA-256 against the link's kept
  `file_sha256`, answering `changed` per link (`component_link.rs:7235-7527`, esp.
  `:7487-7492`), and records `(mtime, len)` stamps (`:7522`, field doc `lib.rs:1628-1631`).
- On tab switch back to a design, the UI re-reads links whose files changed
  (`linked_source::update_changed`, `linked_source.rs:313-391`), off the window thread, as one
  undo step, but only inside the design's own folder or user-allowed folders
  (`linked_file_folders` preference; otherwise it asks — `:347-357`). This is the closest thing
  to "live" and it is pull-based, folder-scoped and user-visible.
- **[PROPOSED]** the workspace tree badges each member whose links are stale (same
  `component.links` data, per open member) and offers one "Update references" action (§6.3).

**Update operation.** The user explicitly updates.
*[EXISTING]* per design: `component.update_links` (one undo step; replaces changed `Import`
content, realigns names, keeps local overrides). Across designs: `assembly.propagate` updates
every dependent found by folder scan **in its own session** — but `dry_run` defaults to true
(`where_used.rs:552-556`) and it refuses designs open in a tab or locked
(`refusal`, `where_used.rs:399-410`). **[PROPOSED]** the workspace-level update action
therefore runs `component.update_links` *inside each dependent's open tab* (window-orchestrated,
like `document.activate`), which sidesteps the lock refusal entirely; `assembly.propagate`
remains the tool for designs closed elsewhere.

**Recompute.** *[EXISTING]* — after an `Import` feature's content is replaced, the dependent's
model refreshes like any edit (`s.refresh()`, `component_link.rs:4346`); joints on linked faces
stay on their faces through `link_faces` remapping (`document.rs:6068-6072`,
`component_link.rs:4785`).

### 5.2 What already supports this, and what is new

| Step | Mechanism | Status |
|---|---|---|
| Insert A's geometry into B | `component.insert_design` (+ `structure`/`flexible` options) | **[EXISTING]**, runtime-proven |
| Fingerprint the source | `content-v1:` SHA-256 of authored content | **[EXISTING]** (`component_link.rs:2013-2077`) |
| Detect staleness | `component.links` `changed` + stamps | **[EXISTING]** |
| Pull-based refresh on tab return | `linked_source::update_changed` | **[EXISTING]** |
| Explicit update | `component.update_links` | **[EXISTING]** |
| Folder-wide dependent update | `assembly.propagate` (dry-run default; skips locked) | **[EXISTING]** |
| Dependent search | `inspect.where_used` | **[EXISTING]** |
| Name/face survival through update | `source_names` + `Feature::link_faces` | **[EXISTING]** |
| Cycle refusal | `check_component_cycles` / `LinkCycle` | **[EXISTING]** |
| Workspace-wide staleness view | badge per member from `component.links` | **[PROPOSED]** (UI) |
| One-action update across open members | window-orchestrated `component.update_links` per tab | **[PROPOSED]** (UI) |
| Live references | — | **deferred** (ADR-0001: later ADR; needs cross-design topology identity that does not exist, assessment §1.5) |

### 5.3 Failure and edge handling (all existing, surfaced by the workspace)

- **Deleted source object**: update realigns what it can; a reference that cannot be re-found
  fails loudly — the design's error results are reported, never guessed (assessment: "loud
  failure philosophy"; `failing()` in `where_used.rs:413-415` shows the pattern).
- **Deleted/changed source file**: link problem strings (`component_link.rs:342-362`); the tab
  shows the link as needing Update Links; a missing file holds the link back instead of
  loading something else (`linked_source.rs:352-357`).
- **Incompatible update** (source now fails to evaluate, or a cycle appears): update reports
  per-link `failed [{component, name, error}]` (`component_link.rs:116-122` spec) and keeps the
  old bodies — "one that cannot be read holds up no other, keeps its bodies and is tried again
  next time" (`linked_source.rs:309-312`).
- **No silent geometry changes**: geometry changes only through (a) an explicit user command
  (undoable), or (b) the tab-return auto-refresh, which is user-visible, folder-scoped, and
  also one undo step. The workspace adds no automatic update path.

### 5.4 File placement convention

v1 keeps every member file **flat in the same folder as the workspace file** (member `path` =
bare file name). Reasons: the browser's OPFS save route only accepts flat names
(`disk.rs:48-56`), flat siblings keep `DesignLink` relative resolution trivial (links from a
member to another member are bare names, resolved against the member's own folder —
`design_link.rs:153-160`), and "a folder of designs can move together" is the existing
convention (`design_link.rs:1-9`). Moving a whole workspace later = Save As the manifest to a
new folder + rebase member paths (the existing `rebase` rule) — or, on web, the app copies the
flat files; recorded as a known limitation of the flat convention.

---

## 6. User experience

The existing SolidCraft interface is retained; the workspace is layered on top of it through
mechanisms that already exist. Per `docs/assessment/UI_CUSTOMIZATION.md`, what is configurable
today stays configurable; the items below are contained `ui-egui` code changes, not a redesign.

### 6.1 Document start/open [PROPOSED, small]

- Start page (`crates/ui-egui/src/home.rs`): workspaces appear in recent files like designs
  (the recent list is a prefs-backed `Vec<String>`, `home.rs:15, 57, 143-154`); opening a
  `.scwks` runs the workspace-open flow (§6.2) instead of `doc.open`. The start page already
  composes `ui_kit` components and does off-thread existence checks (`home.rs:89-91, 698-731`),
  so this is additive.
- `doc.open {path}` on a `.scwks` path: engine handler reads + validates the manifest, stats
  members, returns the member list; the window intercepts (the `document.list` pattern,
  `cmd/documents.rs:1-4`) and opens the workspace. A headless caller gets the same JSON without
  tabs.

### 6.2 Workspace open behavior [PROPOSED]

Opening a workspace: read manifest → stat every member (off-thread) → create the open-workspace
state (member list + missing flags + active id) → open the active member's design in a tab if
it has a file. Members open lazily from the tree; nothing is evaluated until its tab opens
(open cost stays the existing per-design cost; a windowed open may show a provisional model
while rebuilding, `file.rs:2538-2548`).

### 6.3 Tabs and the document tree [PROPOSED, contained]

- **Member tabs**: members that are open designs are ordinary `Documents` tabs
  (`documents.rs:274-342`), shown in the existing app-bar tab strip (`crates/ui-kit/src/app_bar.rs:1-6`).
  The tab strip already supports badges (`tab_badges`, `documents.rs:3685`;
  `crate::app_bar::TabBadge`), so a stale-reference dot per tab is a small addition.
- **Workspace tree**: a new panel kind showing Workspace → Part Studios / Assemblies / Drawings
  with names, stale badges and context actions (open, rename, remove, update references).
  Panel kinds are registered in the `Product` enum (`crates/ui-egui/src/panel_runtime/production.rs:24-38`)
  — adding one is a contained code change per UI_CUSTOMIZATION §2.1; the universal panel host
  (`docs/panel-foundation.md`) and saved panel layouts need no change. The tree reuses the
  content/placement split (`semantic_content.rs`) and must satisfy the `ui-containers`/
  `ui-modules` gates (`cargo xtask ui-containers`, `ui-modules`).
- **Switching**: picking a tree row or tab runs the existing switch machinery
  (`documents::switch`, `documents.rs:852-908`), which already auto-refreshes links on switch
  (`:897`). Ctrl+Tab cycling works unchanged (`:913-920`).
- **Create/rename/duplicate/delete members**: context-menu entries in the tree (menu contents
  are code in one function, `context_menu.rs`, per UI_CUSTOMIZATION §2.6) running the
  `workspace.*` commands (§7). Duplicate member = `component.extract`-style "copy to a new
  file" is out of v1 scope; v1 duplicate = add a member pointing at a file the user picks, or
  Save As a copy first. Recorded as a limitation.

### 6.4 Stale references and updates [PROPOSED, small]

- Badge on tree rows and tabs when `component.links` reports `changed` for that member's links
  (data already produced; `component_link.rs:7487-7492`).
- "Update references" action: for each open dependent member, run `component.update_links` in
  its tab (one undo step each, or batched through the existing coalescing,
  `lib.rs:1087-1096`), then report per-member results (updated/unchanged/failed — the result
  shape already exists, `component_link.rs:116-122`).
- The existing folder-permission prompt (`link_folders_prompt`) and the `update_changed_links`
  preference keep their meaning; workspace members are inside the workspace's own folder, so
  they are always in the "allowed" case (`linked_source.rs:347-357`).

### 6.5 What this does NOT change

Ribbon, dialogs, sketch UI, viewport, themes, shortcuts, panel layouts: all as today. The D4/D5
shell-preset work (`docs/design/ui-architecture.md`) remains the M3 concern for Onshape-style
chrome; nothing in the workspace layer depends on it.

---

## 7. Commands [PROPOSED]

All new commands follow `.agents/skills/solidcraft-commands/SKILL.md`: dotted lowercase ids,
input contract + output schema (`crates/engine/src/schema/`), locale label `cmd.<id>` in a
pending catalog, help text for ribbon-shown ones, hostile-parameter validation returning
`BadParams`, undoable by default where they change a design (they don't — they change files,
so most are `.noundo()` like `document.list`/`component.links`).

| Command | Scope | Behavior |
|---|---|---|
| `workspace.new {name?}` | window | create an in-memory workspace (no file yet); tree appears |
| `workspace.open {path, member?}` | engine reads + validates manifest, stats members → window opens state + member tab | headless: returns members/missing JSON |
| `workspace.save {path?}` | write manifest atomically; ensure members saved (prompt for unsaved) | `file.save_all` pattern for members |
| `workspace.save_as {path}` | rebase member paths to the new folder (the `rebase` rule), write manifest | |
| `workspace.list {path?}` | members of a saved workspace file (headless truth) | read-only |
| `workspace.close` | window: forget workspace state; member tabs close with existing prompts | |
| `workspace.add_member {kind, name, path?}` | window: open a design/drawing (new or existing file), record member with a fresh id | |
| `workspace.remove_member {id}` | confirmed; close tab; manifest entry gone; file kept on disk | |
| `workspace.rename_member {id, name}` | manifest-only display rename (§4.4) | |
| `workspace.reorder_member {id, before?}` | manifest order | |
| `workspace.set_active {id}` | window: activate that member's tab (`document.activate` machinery) | |
| `workspace.check {path?}` | per-member link status for open members (`component.links` data) + file presence for closed ones | read-only |
| `workspace.update_references {members?}` | window: `component.update_links` in each open dependent; report per member | one undo step per design |

Engine handlers for the file-level commands (`open`/`save`/`save_as`/`list`/`check`) live in
`crates/engine/src/cmd/workspace.rs` and are stateless (they take explicit paths); the window
intercepts the tab-orchestration ones exactly as it does `document.list`/`activate`/`close`
(`cmd/documents.rs:1-4`). No workspace state enters `Session`.

---

## 8. Persistence and reliability

### 8.1 Save and reopen

- **Workspace save**: manifest written atomically (`safe_write::write_atomic`, `.bak` kept;
  `safe_write.rs:516-518`). Members save through their existing per-design atomic saves.
  There is no cross-file transaction: a save interrupted after the manifest write leaves the
  previous member files intact (members are only ever added/removed by explicit confirmed
  actions that save their files first), and an interrupted member save leaves that member at
  its previous state with the manifest possibly naming a stale path — detected at next open by
  the stat check (§6.2) and recoverable through the member's `.bak`.
- **Reopen**: manifest read (bounded size, validated) → members listed → designs open on
  demand. A corrupted manifest is refused with a clear error (like every bounded reader, e.g.
  `container.json` ≤ 4096 bytes, `design.rs:514-527`); a corrupted member file fails only that
  member, through the existing design open path (tolerant newer-file salvage,
  `newer_file.rs:1-23`, applies to members).
- **Stable references after reopening**: member ids live in the manifest; member paths are
  relative and rebased by the existing rule; `DesignLink`s inside members are relative to their
  design's folder, which is the workspace folder — so the whole set moves together if the files
  move together (the convention `design_link.rs:1-9` already guarantees).

### 8.2 Autosave and recovery

Unchanged per design: each open member tab keeps its `Autosaver` (`DocSlot.autosave`,
`documents.rs:42`; 5-minute default, `ui-egui/src/lib.rs:1635`; atomic recovery entries,
`recovery.rs:1-8`; web: OPFS recovery files, `files.rs:32-39`). The manifest needs no autosaver:
structural changes are immediate writes (§4.7). After a crash, the existing recovery flow offers
each unsaved design; reopening the workspace then offers to recover its members through that
same flow. A workspace whose member files were never saved recovers to "manifest without those
members" — recorded as an accepted limitation (member creation saves the member's file before
recording it, §7 `workspace.add_member`).

### 8.3 Large documents

- The manifest is tiny (≤ 1 MiB, §3.3); workspace open costs one file read + N stats, never N
  evaluations.
- Per-design limits are unchanged (256 MiB default, 10 000 entries, `design.rs:38, 127-138`);
  a workspace of large designs is just N large files.
- On wasm the startup and open costs are the existing ones (assessment: synchronous open,
  77.8 MB gzip wasm — TECHNICAL_GAP_ANALYSIS §2 P3); the workspace does not add evaluation
  work, and lazy member open keeps the tree cheap. A measurement task in Phase 1E covers a
  20-member workspace.

### 8.4 Backups

v1 relies on the existing `.bak` per file. A "keep N backups of the whole workspace" feature is
deferred (it would need a multi-file copy policy; `write_files_atomic`,
`safe_write.rs:537-625`, is the building block if ever wanted). No databases, no networking,
no cloud (constraint).

---

## 9. Existing vs proposed — one table

| Concern | Status | Where |
|---|---|---|
| Design = timeline + bodies + origin + undo + autosave | **[EXISTING]** | `crates/doc`, `crates/engine` |
| Tabs, per-tab sessions, switch, close prompts | **[EXISTING]** | `crates/ui-egui/src/documents.rs` |
| Cross-design insert/update/fingerprint/cycles/names | **[EXISTING]** | `component_link.rs`, `design_link.rs` |
| Dependent search, folder propagate (dry-run default) | **[EXISTING]** | `where_used.rs` |
| Stale detection on tab return, folder permissions | **[EXISTING]** | `linked_source.rs` |
| Drawings referencing designs by path | **[EXISTING]** | `drawing.rs`, `drawing_file.rs` |
| Atomic saves, `.bak`, recovery, OPFS/disk routing | **[EXISTING]** | `safe_write.rs`, `recovery.rs`, `disk.rs` |
| Format families, pending/fold, newer-file tolerance | **[EXISTING]** | `crates/format`, `format/pending/` |
| Command system, contracts, browser bridge, MCP | **[EXISTING]** | `cmd/mod.rs`, `schema/`, `api.rs` |
| `crates/workspace` data model + format family | **[PROPOSED]** | new crate (§3.2-3.4) |
| `.scwks` container + detection + registry row | **[PROPOSED]** | `crates/io` (§3.4) |
| `workspace.*` commands | **[PROPOSED]** | `crates/engine/src/cmd/workspace.rs` (§7) |
| Workspace state, tree panel, badges, update action | **[PROPOSED]** | `crates/ui-egui` (§6) |
| Start-page workspace entries | **[PROPOSED]** | `home.rs` (§6.1) |
| Layer/gate registration (layers.rs, PATH_GATES, locale) | **[PROPOSED]** | xtask (§10) |
| Live cross-design references | **deferred** | later ADR (ADR-0001) |
| Document-level undo of structural changes | **deferred** | §4.7 |
| Workspace versioning/history | **deferred** | §4.8 (mechanism ready) |
| Member duplication, whole-workspace backup copies | **deferred** | §6.3, §8.4 |

---

## 10. Constraints compliance and gate work

- `crates/doc`, kernel, eval engine: **untouched** (ROADMAP M2 requirement; ADR-0001
  decision 5). The only shared-crate touches are additive: `crates/io` (new module + registry
  row + detection branch), `crates/engine` (new cmd module + schema), `crates/ui-egui` (new
  module + panel kind + menu entries), `xtask` (layer registration + gate paths).
- Layering (`cargo xtask layers`): new crate registered at L2; io L3 → workspace L2; engine
  L4; ui-egui L5 (`xtask/src/layers.rs:97-104`).
- Format gates: `scripts/test-format-pending.sh` and CI `PATH_GATES`
  (`xtask/src/ci.rs:35-60`) currently watch `crates/doc/src/format/**` and
  `crates/doc/src/drawing/format/**`; they must gain `crates/workspace/src/format/**` so the
  new family's pending files get the same merge/fold testing.
- Commands: locale labels via `cargo xtask i18n --add-missing` (pending catalogs), `cargo xtask
  lists` for sorted lists, `cargo xtask features` for the generated feature list (not committed
  by hand).
- Crash safety: every new command validates hostile parameters and returns `Result`; no
  unwrap/expect/panic outside tests; the `hostile_params_never_panic` corpus gains the new
  command ids (`xtask/src/lists.rs` keys).
- Wasm: the new crate is pure Rust + serde; `cargo xtask wasm` and `web-offline-test` must
  pass (they gate every change).
- Naming: "workspace" everywhere in code and UI; the product's "Document" maps to it (§1). The
  SolidCraft brand rules are untouched (no artwork changes).

---

## 11. Unresolved technical risks

1. **OPFS flat-name clutter (web).** All members are flat siblings in OPFS (`disk.rs:48-56`);
   many workspaces share one flat namespace, so file-name collisions between workspaces are
   possible (mitigation: derive member file names from workspace name + member name, check on
   save, refuse with a clear error). A per-workspace OPFS subdirectory would need
   `getDirectoryHandle(…, {directories: true})` support in `apps/solidcraft-web` — deferred,
   flagged, not needed for v1.
2. **No live references.** Accepted (ADR-0001). The mitigation is visibility: badges + the
   existing tab-return refresh + one-action update. Users coming from Onshape will expect live;
   the UI must never imply it.
3. **`assembly.propagate` lock refusals.** Designs open in tabs cannot be propagated into
   (`where_used.rs:399-410`); the workspace update action must run updates in-tab. Any future
   "update everything closed too" flow must respect locks and report skips.
4. **Upstream churn.** `crates/io`, `crates/engine`, `crates/ui-egui` are upstream files; the
   fork pins and cherry-picks (ROADMAP "Ongoing"). Additive modules minimize conflicts, but the
   pin policy must own the workspace code's upstream drift.
5. **Three name spaces.** Workspace name / member display name / design name can diverge by
   design (§4.4). The convention is documented; if users later want the design name synced, it
   is a per-member action, not a default.
6. **Drawing members.** A `.scdwg` member's sources are paths relative to the drawing file's
   folder (`drawing.rs:314-318`) — inside a workspace folder they resolve to sibling members
   naturally. Drawings stored *inside* a design (`Document.drawings`, `document.rs:6754-6759`)
   are not workspace members in v1; only `.scdwg` files are. Convention recorded.
7. **Format family bootstrap.** The workspace crate's `build.rs` must reuse
   `solidcraft_format::build::lists` (currently `pub`, `crates/format/src/build.rs:31`) with a
   third family entry; the generator's contiguous-numbering and `//!`-note rules apply from day
   one. Small, but it is the one place the new crate touches build machinery.
8. **wasm scale.** Unchanged from the assessment (synchronous open, 77.8 MB gzip, no documented
   memory ceiling); the workspace adds no evaluation work but Phase 1E must measure a
   multi-member workspace open on web.

---

## 12. Verdict

The workspace layer is implementable **without invasive changes to SolidCraft's core**:
`crates/doc`, the kernel and the eval engine are not modified at all; the new code is one new
L2 crate plus additive modules in `io`, `engine` and `ui-egui`, each following a pattern that
already exists in that crate (drawing container, `document.list` interception, panel kinds).
The cross-reference workflow is the assessment's Approach A, whose mechanics are runtime-verified
today; the only genuinely new semantics are visibility and orchestration of existing mechanisms.
The recommended implementation order, phase breakdown and test strategy are in
`WORKSPACE_IMPLEMENTATION_PLAN.md` and `WORKSPACE_TEST_STRATEGY.md` beside this document.