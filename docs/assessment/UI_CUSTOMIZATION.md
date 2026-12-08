# UI customization evaluation — moving toward an Onshape-style experience

**Date:** 2026-12-08 · **Baseline commit:** `643b185a3f`
Desktop (`apps/solidcraft`) and web (`apps/solidcraft-web`) run the **same** egui app
(`solidcraft_ui_egui::SolveApp`, `crates/ui-egui/src/lib.rs:887`), so any restyle applies to both.

---

## 1. Existing UI architecture

| Crate | Role |
|---|---|
| `crates/ui-egui` | The egui front end: `SolveApp`, ribbon, browser, timeline, ~60 dialogs, ~35 sketch files, viewport, prefs, panel runtime (525 files) |
| `crates/ui-kit` | Tokenised egui widget library: `Container`/`Window`/`Panel`/`Menu`, ribbon, app bar, start page, prefs window, theme-file parser, panel-host chrome |
| `crates/look` | Icons (SVG masters + code-drawn glyphs), fonts, **25 built-in theme JSONs** (`themes/`) |
| `crates/theme` | Token contract: `Tokens` (~309 fields), tab accents, WCAG helpers |
| `crates/panel-layout` | Toolkit-free panel placement **as data**: registry, `Layout`/`Section`/`Column`, allocator, persistence, tool-form vocabulary |
| `crates/views` | Design views as data (Model/Sheet/Render/Animation), split-view tiles, saved in user settings |
| `crates/ui-intent` | Toolkit-free content descriptions (the new module system): `Node` tree, `Module` trait, runtime |
| `crates/ui-registry` | Widget handle/rect registry (tests, control channel find widgets by name) |
| `crates/ui-text` | Toolkit-free i18n: 38 locale catalogs, keyed strings |

**Enforcement gates that constrain any restyle:**
- `cargo xtask ui-containers`: every outer host must be `ui_kit::Container`; raw egui
  `Area/Panel/Window/Popup` and tooltips rejected.
- `cargo xtask ui-modules`: `src/modules/` must be toolkit-free; `xtask/ui-in-situ.txt` (202
  entries) is a ratchet — in-situ surfaces can only shrink.
- `cargo xtask layers`: shared crates may not depend on any UI toolkit.

**Key discovery — an accepted design doc for exactly this goal:**
`docs/design/ui-architecture.md` (accepted 2026-12-05, decisions D1–D18) plans "familiar layouts
(SolidWorks-, **Onshape-**, Shapr3D-style)" as *layout data presets*: "what varies is where surfaces
sit and which presenter shows a role (ribbon vs command manager vs contextual palette); content,
commands, behaviour must not vary." D4 defines a `shell` section (`bands: role → Band`,
`presenters: role → PresenterVariant` such as `"ribbon"` vs `"command-manager"`). Implementation is
at an early milestone (only `command_catalog`, `command_search`, `status_line` modules exist).
`docs/design/ux-redesign/README.md` holds current ribbon-redesign mockups; `docs/panel-foundation.md`
documents the universal panel host that already exists.

---

## 2. Customization points by area

### 2.1 Workspace layout and panel management — **configurable today**
- Docks/stacking/tabs/floating/pop-out/drag-resize all live in the panel runtime + `panel-layout`
  allocator; layout saved under the `panel_layout` preference; named layouts/workspaces can be
  saved/applied/reset (Preferences › Layout); carried between machines via settings profiles
  (`solidcraft-profile/1`, `crates/ui-egui/src/settings_profiles.rs`).
- Chrome mode: Floating vs Compact (`layout` pref); folded ribbon (`ribbon_tabs_only`).
- **Code change needed only** to add/remove panel *kinds* (`panel_runtime/production.rs` `Product`
  enum + registration) or to make chrome switchable (the unimplemented D4/D5 work).

### 2.2 Themes and styling — **configurable today**
- 25 built-in themes; user theme **import/export** (`theme_import`/`theme_export`, persisted in
  `custom_themes` pref); day/night pair + follow-system; per-theme option overrides; accents;
  colour-vision modes; interface scale; viewport theme (`prefs/fields/appearance.rs`).
- Plugin themes: `themes@0.1` capability (up to 8 files per plugin).
- Colours/radii/borders/icon palettes are tokens; **structural chrome geometry** (container shapes)
  is code in `ui_kit/container.rs`/`metrics.rs`.

### 2.3 Feature tree / timeline — **rearrangeable; row rendering is code**
- Browser tree `src/browser.rs` (4.8 k lines); history panel `src/timeline_left.rs` (3.1 k), bottom
  strip `src/timeline.rs` (5.3 k); content separated from placement via `semantic_content.rs`.
- Moving Browser/History between docks/tabs/side = configuration (drag + saved layout);
  `history_in_browser` pref merges history into the browser.
- Changing row rendering, grouping, folders, inline editing = code in those files (medium).

### 2.4 Sketch editing UI — clean engine/UI split
- Solver is toolkit-free (`crates/sketch`); UI is ~35 `sketch_*.rs` files; SKETCH ribbon tab is
  contextual (`sketch_tab_always` pref keeps it). Restyling the sketch experience = code in the
  `sketch_*` UI files + `workspace.rs` SKETCH sections; solver untouched (medium, contained).

### 2.5 Feature dialogs and the command system — declarative per tool
- "Everything is a command": `CommandSpec` registry (`crates/engine/src/cmd/mod.rs:475`,
  `command_specs()` at `:758`); every command runs identically from toolbar, script, CLI, control
  channel and MCP.
- Dialogs are declared per tool (`src/tool_definitions.rs`) over the toolkit-free field vocabulary
  (`panel-layout/src/form.rs`); plugin commands project their JSON schemas into the same forms.
- **Ribbon layout is declarative data but compiled in**: `src/workspace.rs` (`TABS`, `SECTIONS`,
  `GRIDS`, `PLACEMENTS`) consumed by `src/toolbar.rs` (9.8 k lines).
- User customization without code: pin/unpin, remove, drag-reorder, large/small icons, hide tabs
  (`src/toolbar_custom.rs`, persisted, exported with shortcuts); S-key command search;
  `ui.palette` control handle.

### 2.6 Selection and context menus — contents are code, prefs are not
- `src/context_menu.rs` (5.9 k): `Target` enum + `items()`; radial marking menu
  (`ui_kit/radial.rs`) and Shift+S quick menu (`src/quick_menu.rs`) with on/off prefs.
- Menu *contents* = code (one function); which menus appear = partly preference.

### 2.7 Keyboard shortcuts — **fully user-customizable**
- Rebind/clear/multi-key in Preferences › Shortcuts (`src/keymap.rs`, conflicts reported,
  reserved keys protected).
- **7 CAD keyboard profiles ship as JSON**, including **`onshape.json`**
  (`crates/ui-egui/keyboard-profiles/`: blender, freecad, fusion, inventor, nx, onshape,
  solidworks) — selecting one is a preference; adding a preset = drop a JSON file (build-time embed).

### 2.8 Toolbars and command organization
- See 2.5: ribbon is data-but-compiled; user can hide/pin/reorder; removing/replacing the ribbon
  wholesale is a code change today (edit `workspace.rs` tables + `toolbar.rs`), or becomes a
  *preset* once D4/D5 `shell` presenters land.

### 2.9 Start page / document browser — code, but composes kit components
- `src/home.rs` (2.3 k) builds the start page from `ui_kit` components (`start_page.rs`,
  `file_view.rs`); `?embed=editor` already runs chrome-less on web.
- Application bar items are movable and customizable (`ui_kit/app_bar_items.rs`,
  `src/app_bar_custom.rs`).

### 2.10 Localization — every string keyed
- 38 locales; `tr!`/`msg!` macros checked against `en.json` at compile time; wording changes need
  catalog edits only; adding a language = JSON + one registration.

### 2.11 Plugins — the sanctioned no-fork extension path (additive only)
- Plugins add commands (`<plugin>.<entry>` with JSON schemas → shared dialog forms), menu/ribbon
  slots, up to 8 docked panels each, up to 2 whole **plugin workspaces** (panel-based layouts),
  themes, panel/view shaders, live screens on faces (`docs/plugins.md`, `docs/plugin-panels.md`,
  `docs/plugin-themes.md`).
- They **cannot** remove the ribbon or restructure built-in panels — full shell restyling still
  needs code (or the D4/D5 presets).

---

## 3. Recommended customization strategy

1. **Do not fork the ribbon away first.** Track and, if needed, implement the accepted
   `docs/design/ui-architecture.md` D4/D5 `shell` preset system — it is designed precisely to make
   "ribbon vs command manager vs contextual palette" a *data* choice, with the building blocks
   (`panel-layout`, `ui-intent`, `semantic_content.rs`, universal panel host) already present.
   An Onshape-style layout then becomes a built-in preset + presenter, satisfying the repo's gates.
2. **Use existing configuration for the first pass** (zero code): Onshape keyboard profile, panel
   layout rearrangement + saved named layout, theme file (import your own), folded-ribbon mode,
   app-bar item order, `?embed=editor`-style chrome hiding if a minimal shell is wanted on web.
3. **Use plugins for additive chrome** (extra panels/workspaces/commands/themes) where a fork would
   otherwise be needed.
4. **Code changes, in order of value:** (a) D4/D5 shell presets; (b) new panel kinds if the target
   layout needs surfaces that don't exist; (c) `home.rs`/start-page restyle; (d) context-menu and
   timeline-row rendering tweaks. Each is contained and testable against the ratchet gates.
5. **Preserve the command architecture**: keep "everything is a command"; any new UI surface should
   expose commands through `ui-registry`/control handles so scripts, tests and the browser API keep
   working unchanged.

---

## 4. Estimated complexity

| Area | Today | Complexity to reach Onshape-style |
|---|---|---|
| Panel docks/arrangement | user-configurable, saved | **None** (user) / moderate (new panel kinds) |
| Themes/colours | fully configurable | **None** (colour) / moderate (structural chrome shape) |
| Shortcuts | fully configurable, onshape preset exists | **None** |
| Ribbon hide/pin/fold | configurable | **None** |
| Ribbon-free chrome (command manager / palette) | not implemented | **High today; moderate once D4/D5 land** — the main fork-relevant work item |
| Feature dialogs | declarative per tool | low–moderate (kit-level) |
| Browser/timeline rows | code | moderate |
| Sketch UI | code (clean split) | moderate, contained |
| Start page | code | moderate |
| Context menus | code (one function) + prefs | moderate |
| Adding commands/panels/workspaces | plugins (no fork) | low (plugin) / moderate (built-in) |

**Bottom line:** the engine, command system and panel/theme/shortcut configuration already support a
substantially restyled, Onshape-flavoured experience without touching CAD code. The one genuinely
fork-relevant gap is replacing the ribbon chrome, for which the project has an accepted design
(D4/D5) but no implementation yet — that is the natural first contribution if the fork proceeds.