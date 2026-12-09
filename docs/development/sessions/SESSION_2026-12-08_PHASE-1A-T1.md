# Session handoff — Workspace Phase 1A-T1: data model

- **Date:** 2026-12-08 · **Branch:** `main` · **Base commit:** `26ac4f67ea` ("docs: establish
  ForgeCAD product foundation")
- **Objective:** Phase 1A-T1 of the approved workspace design — create the new `crates/workspace`
  crate with the foundational data model only (no format family, no io, no engine, no UI).
- **Outcome:** COMPLETE, uncommitted. The crate builds, 25/25 tests pass, fmt/clippy/doc/wasm/
  layers/lists gates are clean, and the diff is limited to the new crate plus three registration
  lines. Evidence labels below: **[verified]** = observed in this session.

Design sources (read in full before implementing): `WORKSPACE_ARCHITECTURE.md` §3.2–3.4,
`WORKSPACE_IMPLEMENTATION_PLAN.md` (1A-T1), `WORKSPACE_TEST_STRATEGY.md` §2.1 — all three still
live in `docs/product-assessment/` (untracked; see "Outstanding work": that directory is no
longer canonical per `docs/decisions/MIGRATION-FROM-FORGECAD.md` §6).

---

## 1. What was built

### Files created (`crates/workspace/`, package `solidcraft-workspace`)

| File | Contents |
|---|---|
| `Cargo.toml` | deps: `solidcraft-geom`, `serde`, `serde_json`, `thiserror`, `web-time` (all workspace entries; no new third-party crates) |
| `src/lib.rs` | crate docs, `WorkspaceError`/`Result`, re-exports, crash-safety lint lines (as every crate carries) |
| `src/workspace.rs` | `Workspace`, `Member`, `MemberKind`, limits, `validate`, `new`, `allocate_id`, `add_member`, `member` + 17 tests |
| `src/ids.rs` | `IdSource` (splitmix64 allocator), `new_workspace_id`, re-export of `solidcraft_geom::ids` wire form + 5 tests |
| `src/metadata.rs` | `Metadata` (transparent bounded-shape map) + 3 tests |

No `build.rs` (the format family arrives in 1A-T2). No `docs.rs`-style extras.

### Files edited (registration only — 3 lines + lockfile)

- `Cargo.toml` (root): `solidcraft-workspace = { path = "crates/workspace" }` in
  `[workspace.dependencies]` (the convention every crate follows; needed by 1A-T4's engine).
- `xtask/src/layers.rs`: `("workspace", Class::Layer(2))` beside `doc` — required, the gate
  refuses unregistered workspace crates (`layers.rs:340`, `Violation::Unregistered`).
- `Cargo.lock`: auto-updated by cargo (new package entry only).

**Not touched:** `crates/doc`, kernel, eval, `crates/io`, `crates/engine`, `crates/ui-egui`,
apps, existing assessments, the three design deliverables. **[verified]** via `git status`/`git diff`.

---

## 2. Types and public API

```rust
pub enum MemberKind { PartStudio, Assembly, Drawing }   // snake_case on the wire
impl MemberKind { pub fn extension(self) -> &'static str }  // "sc" / "scasm" / "scdwg"

pub struct Member {            // deny_unknown_fields; Clone/Debug/PartialEq/Eq
    pub id: u64,               // #[serde(with = "crate::ids")] — base32 text in a file
    pub kind: MemberKind,
    pub name: String,          // display-only; never synced with a design's name
    pub path: Option<String>,  // whole in memory; relative (with /) in a saved manifest; None = no file yet
}

pub struct Workspace {         // deny_unknown_fields; Clone/Debug/PartialEq
    pub format: String,        // required; "solidcraft-workspace/1" from Workspace::new
    pub format_pending: Vec<String>,  // default, skipped when empty (inert until 1A-T2)
    pub id: String,            // saved identity, minted by ids::new_workspace_id()
    pub name: String,
    pub members: Vec<Member>,  // display order; ids stable for a member's life
    pub active: Option<u64>,   // base32 text or null; default, skipped when None
    pub metadata: Metadata,    // default, skipped when empty
}

impl Workspace {
    pub fn new(name: &str) -> Result<Workspace>;
    pub fn validate(&self) -> Result<()>;
    pub fn allocate_id(&self, id_source: &mut IdSource) -> Result<u64>;   // mirrors Drawing::allocate_id
    pub fn add_member(&mut self, id_source: &mut IdSource, kind: MemberKind,
                      name: &str, path: Option<&str>) -> Result<u64>;
    pub fn member(&self, id: u64) -> Option<&Member>;
}

pub mod ids {
    pub use solidcraft_geom::ids::{ID_CHARS, decode, deserialize, encode, option, serialize};
    pub fn new_workspace_id() -> String;                 // "{32-hex epoch}-{serial}"
    pub struct IdSource { … }                            // seeded / from_entropy / seed / next(&BTreeSet<u64>)
}

pub struct Metadata(pub serde_json::Map<String, serde_json::Value>);  // transparent; is_empty()
pub const MAX_MEMBERS: usize = 1000;
pub const MAX_NAME_BYTES: usize = 256;
pub const MAX_MANIFEST_BYTES: usize = 1 << 20;           // enforced by the reader (1A-T3), not the model
pub enum WorkspaceError { Invalid(String) }  pub type Result<T> = …;
```

## 3. Validation rules and limits (all in `Workspace::validate`)

| Rule | Value | Source of the rule |
|---|---|---|
| Workspace/member name | 1..=256 bytes, not only spaces, no control characters | drawing's `check_name` (`drawing.rs:1222`) |
| Member id | never 0; unique within the workspace | drawing's id loop (`drawing.rs:974-978`); 0 = a design's root |
| Member path (`Some`) | not empty, not only spaces, no control characters; length bounded by the manifest only | drawing's `check_source_path` (`drawing.rs:323`) |
| Member count | at most 1000 (`MAX_MEMBERS`, mirrors `MAX_DRAWINGS`) | architecture §3.3 |
| `active` | must name one of the workspace's members, or be `None` | drawing's reference-resolution precedent ("a revision tag is on one of the drawing's sheets") |
| Manifest size | at most 1 MiB (`MAX_MANIFEST_BYTES`) — **the reader enforces it (1A-T3); the model holds no bytes** | architecture §3.3 |

Deliberately **not** judged here (matching the drawing precedent, documented in
`check_member_path`): whether two paths name one file, whether a path is absolute or climbs out
of the workspace folder — "only the file system can say (`a/../p.sc` and `p.sc`)"; that judgment
belongs to the engine commands (1A-T4). Duplicate member *ids* are refused; duplicate *paths*
are not.

`add_member` checks the member's own rules and the count before mutating, then allocates a fresh
id. `validate` is the whole-record rule set a reader (1A-T3) calls after deserializing.

## 4. Serialization behaviour

- Plain serde JSON, derived on all types; `deny_unknown_fields` on `Workspace` and `Member`
  (the drawing's precedent) — unknown fields are a clear error, never kept.
- **Ids are written as 13 characters of Crockford base32 text** (`#[serde(with = "crate::ids")]`,
  re-exported from `solidcraft_geom::ids`), and `active` via `crate::ids::option` (null or text).
  This is the one form every SolidCraft file writes ids in, and it keeps random `u64`s exact
  through JSON clients (including JavaScript) that cannot hold a `u64` as a number.
- `format` and `id` are required; `format_pending`, `active`, `metadata`, `Member::path` are
  optional and skipped when empty/None (the drawing's field style).
- Round trip is exact: `from_str(to_string(w)) == w` for populated, empty and minimal manifests
  (tested), and ids survive byte-identically (tested, including `u64::MAX`).
- Hostile input is refused with errors, never panics: malformed JSON, wrong types, missing
  required fields, unknown fields, unknown/mis-spelled kinds, non-base32 or zero ids,
  non-object metadata — 27 cases tested.

## 5. Test coverage and results

`cargo test -p solidcraft-workspace`: **25 passed, 0 failed** **[verified]**.

- Creation: `a_new_workspace_is_empty_and_valid`, `a_new_workspace_refuses_a_bad_name`.
- Members of all three kinds: `members_of_every_kind_are_added` (with and without a file).
- Id uniqueness/stability: `added_ids_are_unique_and_never_zero` (50 members, seeded replay
  gives the same ids), `a_seeded_source_repeats_its_ids_and_never_gives_one_twice` (splitmix64's
  published first outputs pinned), `a_taken_id_or_0_is_drawn_again`,
  `sources_from_entropy_differ`, `workspace_identities_are_unique_and_shaped`.
- Round trips: `round_trip_keeps_everything` (all kinds, Some/None paths, active, metadata),
  `round_trip_an_empty_workspace`, `a_minimal_manifest_opens`, `ids_are_written_as_base32_text`.
- Invalid/duplicate ids: `validate_refuses_duplicate_ids`, `validate_refuses_id_zero`.
- Invalid names/paths: `validate_refuses_bad_member_names`, `validate_refuses_bad_member_paths`
  (including that `../`, absolute and whole paths are *accepted* by the record — documented).
- Boundary limits: `the_member_count_limit` (1000 fits, 1001 refused, both by adding and by
  validating), `the_name_limit_is_bytes` (256 bytes fit; multi-byte names counted in bytes).
- Hostile/malformed input: `hostile_json_is_refused_not_panicked` (27 cases).
- Empty workspace: covered above. Determinism: every id-dependent test uses `IdSource::seeded`;
  the only random values (`new_workspace_id`) are asserted by shape and uniqueness, never exact.

## 6. Verification (all **[verified]** this session)

| Check | Result |
|---|---|
| `cargo build -p solidcraft-workspace` | OK |
| `cargo test -p solidcraft-workspace` | 25 passed, 0 failed |
| `cargo fmt -p solidcraft-workspace -- --check` | clean |
| `cargo clippy -p solidcraft-workspace --all-targets -- -D warnings` | clean |
| `cargo doc -p solidcraft-workspace` (`RUSTDOCFLAGS=-D warnings`) | clean |
| `cargo check -p solidcraft-workspace --target wasm32-unknown-unknown` | OK |
| `cargo xtask layers` | OK — "70 crates, no layering or solidcore seam violations"; `solidcraft-workspace L2`, depends on `geom` only |
| `cargo xtask lists` | OK |
| `git status` / `git diff` | only the intended files (above); no prohibited subsystem touched |

## 7. Deviations from the approved design (and why)

1. **`IdSource` is mirrored, not imported.** The task says "reuse
   `solidcraft_geom::ids::IdSource`", but no such item exists: the allocator lives in
   `solidcraft_doc::ids` (it returns `DocError`), and architecture §3.2 forbids the workspace
   crate depending on `doc`. Resolution: `crates/workspace/src/ids.rs` carries the same
   splitmix64 allocator (seeded/from_entropy, collision-checked, never 0 — semantics identical to
   doc's, tests pinned to the same published constants), while the *wire form* is reused from
   `solidcraft_geom::ids` (encode/decode/serde), exactly as doc itself does.
2. **Ids serialize as base32 text, not JSON numbers.** §3.3 shows `pub id: u64` without a serde
   annotation; the drawing precedent the architecture cites writes ids as base32 text
   (`drawing.rs:164-165`), and a random `u64` exceeds what JavaScript holds exactly. The Rust API is
   still `u64`; only the file text follows the repo's one id form.
3. **Paths are not policed for traversal/absoluteness in the data model.** The drawing's path
   rule (and the `DesignLink` convention: whole paths are legal in memory) was followed; the
   file-system judgment is deferred to the engine (1A-T4). `..`/absolute paths are accepted by
   the record and tested as accepted.
4. **`Metadata` is a plain transparent map in T1.** Doc's bounded-map reader (`json_budget.rs`,
   1775 lines) was not copied; the approved hostile-input bound for a manifest is its 1 MiB size
   (reader's job, 1A-T3), and doc's own philosophy is "reading never validates" metadata.
5. **`format`/`format_pending` exist but are inert.** Included because §3.3's struct has them and
   the public API must match; their machinery (family, pending files, value checks) is 1A-T2.
   `Workspace::new` writes `"solidcraft-workspace/1"` from a private const.
6. **`MemberKind::extension()` added** (small, beyond §3.3's struct): the task enumerates the
   kinds by extension, and 1A-T3/T4 need the mapping; documented on the method.
7. **`web-time` dependency**: needed for the wasm-safe clock in id minting — the same use doc's
   ids make; std's clock panics on wasm. Not an unrelated dependency.

## 8. Unresolved questions for Phase 1A-T2 (format family)

1. Replace the private `FORMAT_V1` const with the real family: `WORKSPACE: Family<'static>` +
   `build.rs` through `solidcraft_format::build::lists` (the drawing family is the template);
   `Workspace::new` should then write `FORMAT.to_string()`.
2. Should `validate()` (or the reader) check the `format` string against the family — and what
   does a workspace do with a *newer* file (designs/drawings have the salvage mechanism,
   `newer_file.rs`)? Decide before 1A-T3 wires reading.
3. The workspace's own `id: String` is not validated in T1 (the design does not specify a
   shape/limit for it). Decide whether T2/T3 require non-empty/charset, or leave as kept-as-is.
4. Confirm 1A-T3 enforces `MAX_MANIFEST_BYTES` *before* deserializing, and pick the refusal
   message for an oversized manifest.
5. `xtask/src/ci.rs` `PATH_GATES` + `scripts/test-format-pending.sh` must gain
   `crates/workspace/src/format/**` (plan 1A item 4) — with the family, in T2.
6. Whether a member's `path` extension must match its `kind` (currently not enforced: kind is a
   grouping, the path is free) — a UI/engine concern, but the family's format doc should say.

## 9. Current state, git state, outstanding work

- **Git:** branch `main` at `26ac4f67ea`; changes **uncommitted** (per the task: commit only
  after tests pass and the diff is reviewed — both done; awaiting the maintainer's word).
  `git status`: modified `Cargo.toml`, `Cargo.lock`, `xtask/src/layers.rs`; untracked
  `crates/workspace/` (new) and `docs/product-assessment/` (the three design deliverables from
  the previous session, untouched by this one).
- **Outstanding / recommended next:**
  1. Commit this task's diff (new crate + 3 registration lines) as one change.
  2. Relocate the three design deliverables from `docs/product-assessment/` to a canonical
     location (`docs/development/phases/` for the phase spec, per its README; the assessments
     themselves already live in `docs/assessment/`). Not done here: the task forbade rewriting
     them, and moving is a docs decision for the maintainer.
  3. Phase 1A-T2: the `solidcraft-workspace/1` format family (build.rs + `pending/` + PATH_GATES).
- **Continuation instructions (fresh session):** read this handoff, then
  `docs/product-assessment/WORKSPACE_IMPLEMENTATION_PLAN.md` §"Phase 1A" items 1–2 and
  §"Recommended first implementation task"; run `cargo test -p solidcraft-workspace` (expect
  25 passed) and `cargo xtask layers` (expect OK) to confirm the tree is as left.