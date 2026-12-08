# Browser validation — SolidCraft web app

**Date:** 2026-12-08 · **Baseline commit:** `643b185a3f` (main) · **App version shown in UI:** v0.57.0
**Test environment:** Linux aarch64 (NVIDIA Thor), Chrome for Testing 159.0.8154.6 (Playwright
chromium v1255), headless; also chrome-headless-shell 159 for cross-checks.

This document records an actual runtime test of the browser application, not a compilation check.
All results below were produced by driving a real browser against a locally served release build
and observing the live application (screenshots, the app's own control API, and real mouse /
keyboard input). Test harness scripts and raw JSON reports live outside the repository
(`/tmp/opencode/pw/`); the screenshots referenced here are in `screenshots/`.

---

## 1. Build and launch instructions (verified)

### Prerequisites

- Rust toolchain **1.99.1** (pinned by `rust-toolchain.toml`; the workspace builds on 1.95+).
  The `wasm32-unknown-unknown` target must be installed (`rustup target add wasm32-unknown-unknown`).
- [`trunk`](https://trunk-rs.github.io/) (installed with `cargo install trunk --locked`; 0.22.2
  verified here). Trunk downloads `wasm-bindgen` and `wasm-opt` itself on first run.
- Node is **not** required for the build; it is only convenient for serving and for browser
  automation.

### Build (release)

```sh
cd apps/solidcraft-web
trunk build --release --public-url ./
```

- Output: `dist/web/` (configured in `apps/solidcraft-web/Trunk.toml`).
- `--release` maps to Cargo's **`web-release`** profile (root `Cargo.toml`: `opt-level = "s"` for
  size, `opt-level = 3` kept for solidcore, kernel, sketch solver, render and drawing crates;
  no debug info). The mapping is declared in `apps/solidcraft-web/index.html`
  (`data-cargo-profile-release="web-release"`), so a plain `trunk build --release` is correct.
- A post-build hook runs `cargo xtask web-offline`, which writes `sw.js` / `build.json` for
  offline use.
- Verified build time on this machine: ~13 min cold (workspace compile), ~1 min warm.
- Verified artifact sizes (`cargo xtask web-size --site dist/web`):
  raw **219.6 MB**, gzip **77.8 MB**, code section 190.5 MB — within the project's own budget
  (`xtask/web-size-budget.toml`: 256 MB raw / 90 MB gzip; baseline 204.9 MB / 72.3 MB).

### Launch locally

Any static file server with `application/wasm` MIME works. Verified with a 40-line Node server
serving `dist/web` on `127.0.0.1`. The project also ships `trunk serve`
(`Trunk.toml`: `127.0.0.1:8781`), which serves a debug build by default; for release testing use
`trunk serve --release` or serve `dist/web` directly.

```sh
# example (any static server with correct wasm MIME):
python3 -m http.server 8791 --directory dist/web   # or the Node server used for these tests
```

URL flags (from `apps/solidcraft-web/src/main.rs`):

| Flag | Effect |
|---|---|
| `?webgl` | Force the WebGL2 (GL) backend; remembered until `?webgpu` |
| `?webgpu` | Force WebGPU where available |
| `?sample` | Open the sample part on launch |
| `?embed=editor` | Editing embed: no application bar / start page, nothing kept in the browser |
| `?open=<path>` | Open a design from the browser's virtual file system |

### The app's browser command API (used for these tests)

After load, `window.solidcraft` exposes `execute(command, params)`, `request(method, params)`,
`commands()`, `inspect()`, `buttons()` (docs: `docs/browser-api.md`). It runs the same engine
commands, control handlers and undo history as the desktop control channel. This is also how the
project's own CI tests the browser build (`cargo xtask web-api-test --site dist/web`,
`--smoke` for a startup check).

---

## 2. Browser compatibility

| Browser | Result |
|---|---|
| Chrome for Testing 159 (headless, this test) | **Works.** Full UI, modeling, STEP round-trip. |
| chrome-headless-shell 159 | Loads and runs (WebGL2 path); used for cross-checks. |
| Firefox | **Not testable here** (only a broken snap stub on this machine). Not claimed. |
| Current desktop Chrome / Edge (with GPU) | Expected to work; WebGPU path not exercised in this environment (see §4). Manual test instructions in §6. |

The app is an eframe/wgpu web build: it uses **WebGPU where available, WebGL2 otherwise**
(`apps/solidcraft-web/src/main.rs:4`). wgpu selects the backend at runtime; `?webgl` forces GL.

---

## 3. Runtime test results (this environment)

### 3.1 Load and startup

- First load to `window.solidcraft` ready: **5.3 s** (warm OS cache); a cold page load in CI has
  been observed above 90 s on loaded runners — budget generously on slow machines.
- Reload of an already-warm page: **3.9 s**.
- `?sample` page ready in **13 s**; the sample part ("Sample Plate", one body, volume
  34 793.84 mm³) renders fully (screenshot `06-sample-part.png`).
- **Zero console errors, zero page errors, zero failed network requests** across all test runs.

### 3.2 UI, viewport, toolbar, panels, document browser

All present and rendering (screenshots `01-start-page.png`, `02-app-empty.png`):

- **Start page** ("document browser"): New design / New design (inches) / New part / New assembly /
  New drawing / Open / Import; Recent designs; six sample parts with rendered thumbnails;
  Preferences / Keyboard shortcuts / Crash reports navigation.
- **Application bar**: logo, home, File, save, undo/redo, document tabs, search, settings, help.
- **Ribbon**: tabs Model / Surface / Assemble / Insert / Inspect / Annotate / Manage / View /
  Sheet Metal / Weldments, with grouped command buttons (New Sketch, Extrude, Revolve, Hole,
  Fillet, Chamfer, Shell, Press Pull, Move/Copy, Mirror, Pattern, Parameters, Config Table,
  Plane, Axis, Point).
- **Browser panel** (left): design tree — Bodies, Sketches, Features, Origin, Document Settings,
  Named Views, with visibility eyes.
- **History bar** (bottom): ordered feature timeline with per-feature thumbnails and transport
  (step back/forward, play, rollback marker).
- **Viewport**: grid, origin axes/planes, view cube, view toolbar, shaded solid rendering with
  edges.
- **Feature dialogs** open from real ribbon clicks (screenshot `25-extrude-dialog.png`: Extrude
  dialog with Profiles, Name, Direction, Extent Type, Distance, Operation, options, Apply/Done).
- **Context menu** opens from real right-click (screenshot `26-context-menu.png`).

### 3.3 Viewport interaction with real mouse input

- Middle-button drag orbits: camera target and orientation changed (verified by reading
  `ui.inspect` camera before/after).
- Wheel zooms: camera distance 52.7 → 34.6.
- Frame times while interacting: **4–5 ms/frame** (software rendering via SwiftShader).

### 3.4 Real mouse/keyboard UI interaction (no command bridge for the input)

Verified with synthetic but *real* input events (Playwright mouse/keyboard on the page):

- Click "New design" on the start page → start page closes, empty design opens.
- Click "New Sketch" on the ribbon → CREATE SKETCH dialog opens ("click a plane or planar face").
- Click the XY origin plane in the viewport → sketch created on that plane (`Sketch1`, plane
  origin [0,0,0], normal +Z).
- Press `L` → tool becomes `sketch.line`; two clicks on the canvas draw a line (sketch reports
  1 curve, 3 points). Screenshot `40-line-tool.png`.
- Click "Extrude" on the ribbon → EXTRUDE dialog opens and waits for profile selection.
- Right-click in the viewport → context menu (Repeat Extrude, Create Sketch, Pan, Zoom, Orbit,
  Fit, Home View, Extrude, Fillet, Measure, Undo, Redo, …).
- `Ctrl+Z` / `Ctrl+Y` undo/redo a created body (body count 1→2→1→2).

Not achieved with synthetic input (recorded honestly): opening the `S`-key command search did not
trigger from a bare `s` press in this harness (focus-dependent), and completing a fully drawn
rectangle purely by clicking requires selecting the rectangle tool first — both are harness
limitations, not observed application faults.

### 3.5 Creating and editing a simple solid

- `solid.box` (30×20×10) via the command bridge: body created, measured volume **6000 mm³**
  exact; undo/redo works; screenshot `03-box-created.png`.
- Full parametric edit of an existing solid (extrude thickness 8→12 mm with downstream fillet /
  hole / pattern recompute) verified in the workflow test — see `MECHANICAL_WORKFLOW_TEST.md`.
- Save to browser storage (`file.save_as /opfs/validation-box.sc`, 36 KB), page reload, reopen:
  both bodies restored with exact volumes. Persistence across reloads works.

### 3.6 WebGPU / WebGL2

- `navigator.gpu` is present (secure context) but `requestAdapter()` returns **null** in this
  headless environment under every flag combination tried (`--enable-unsafe-swiftshader`,
  `--use-angle=swiftshader`, `--use-vulkan=swiftshader`, `--enable-features=Vulkan`,
  `--in-process-gpu`, headful on Xvfb). The system Vulkan loader *does* enumerate the NVIDIA Thor
  GPU (`vulkaninfo`), so this is a limitation of headless Chrome's GPU process on this platform,
  not of SolidCraft.
- The app therefore ran on its **WebGL2/GL fallback automatically**: `ui.inspect` reported
  adapter `Gl · ANGLE (Google, Vulkan 1.3.0 (SwiftShader Device …), SwiftShader driver)`,
  renderer `gpu`.
- With `?webgl` forced (fresh context): the app loads, renders, and creates solids
  (box volume 6000 mm³). Screenshot `07-webgl-mode.png`.
- **Conclusion:** the WebGL2 fallback path is verified working. The WebGPU path could not be
  initialized in this environment; see §6 for how to verify it on a desktop machine.

### 3.7 Performance observations

- 4–5 ms frames with software rendering on a small scene; the sample part renders smoothly.
- Command latency (bridge, includes kernel work): box 257 ms, extrude 212 ms, fillet 152 ms,
  hole 275 ms, pattern 152 ms, thickness edit + full recompute ≈ 2 s wall (includes settle).
- The release wasm is large (77.8 MB gzip): first paint after navigation waits on wasm download +
  compilation. On localhost this is seconds; on slow networks it is the dominant startup cost.

---

## 4. Browser-specific limitations and missing features

From code and docs (verified where marked):

1. **WebGPU availability is environment-dependent** (§3.6). On a desktop GPU browser it should
   initialize; untested here.
2. **Compute worker is Forms-only** (`apps/solidcraft-web/src/compute_worker.rs`): the dedicated
   worker runs the same page wasm but only serves Forms (T-spline) checks/previews; general CAD
   compute stays on the UI thread.
3. **STEP parallel body preparation is serial on wasm** (`docs/perf.md`).
4. **"Browser opening still rebuilds synchronously"** (`docs/perf.md`): opening a design blocks
   the UI thread while it evaluates (mitigated by the model cache in the `.sc` container).
5. **View-DXF export is synchronous in the browser** (desktop uses up to 8 workers;
   `docs/roadmap-detail.md`).
6. **OpenGL backends clamp anti-aliasing to 1×** (`docs/roadmap-detail.md`).
7. **JS API caps**: 16 MiB JSON per call, 256 pending requests, requests run on the UI thread
   between frames, hidden tabs delay completion (`docs/browser-api.md`).
8. **File access is limited to the browser's virtual file system** (OPFS + IndexedDB handles);
   no arbitrary desktop filesystem access (`docs/browser-api.md`).
9. **wasm memory ceiling**: no documented 4 GB/heap policy found; not stress-tested here
   (UNVERIFIED).

---

## 5. Errors encountered during testing

- **None from the application.** Zero console errors, zero page errors, zero failed requests in
  every run (startup, workflow, UI interaction, cross-design, sample, `?webgl`).
- **The repo's own smoke harness (`cargo xtask web-api-test --smoke`) times out on this machine —
  root-caused, and not an app fault.** Its `Chrome::launch`
  (`xtask/src/web_offline_test.rs:1708-1717`) passes no software-rendering flag. On this ARM64
  machine headless Chrome's GPU process cannot initialize the NVIDIA Thor EGL path (dawn logs
  "Couldn't get proc eglChooseConfig … BackendType::OpenGLES"), and since Chrome M122 software
  WebGL is gated behind `--enable-unsafe-swiftshader`. The page therefore gets neither WebGPU
  ("Failed to create WebGPU Context Provider") nor WebGL2 (`canvas.getContext()` returns null), and
  the app **correctly refuses to start with a clear error** ("SolidCraft failed to start: …
  failed to create wgpu surface … webgl2 not available"). Adding `--enable-unsafe-swiftshader` to
  the identical launch and CDP flow makes the same build reach ready in **5.9 s**. On CI runners
  (which provide lavapipe/GPU) the harness works without the flag; this machine does not.
  All results in this document come from sessions that enable the flag (or run with a working
  GPU path).
- One test-harness bug (my own): calling `timeline.inspect` without its required `feature`
  parameter produced a clean engine error ("invalid parameters … `feature` must be an id or
  name") — the app rejected bad input gracefully instead of crashing.
- A "Recover unsaved design?" dialog appeared when a previous page had unsaved work — expected
  crash-recovery behaviour, not a fault.

---

## 6. Manual test instructions (for a desktop browser, incl. WebGPU)

1. `cd apps/solidcraft-web && trunk build --release --public-url ./`
2. Serve `dist/web` (e.g. `python3 -m http.server 8791 --directory dist/web`) and open
   `http://127.0.0.1:8791/` in desktop Chrome/Edge.
3. Open DevTools console; run `await navigator.gpu.requestAdapter()` — a non-null adapter with
   `info` confirms WebGPU. Then run `await solidcraft.request("ui.inspect")` and read `adapter`:
   it should read `Webgpu · <device>` on a WebGPU machine, `Gl · ANGLE (…) …` on the fallback.
4. Verify: start page renders; `?sample` opens the sample part; draw a sketch on XY (New Sketch →
   click XY plane → rectangle → dimension → finish), extrude 8 mm, fillet 4 vertical edges R5,
   hole + circular pattern; change a parameter and confirm the timeline recomputes; export STEP.
5. For the fallback: open `http://127.0.0.1:8791/?webgl` and repeat steps 3–4; the adapter string
   must show a GL backend and all operations must still work.
6. Optional repo-owned checks: `CHROME=<chrome> cargo xtask web-api-test --smoke --site dist/web`
   (startup + box + save/open + frames) and `cargo xtask web-api-test --site dist/web` (full
   command bridge, drawing export, views persistence).