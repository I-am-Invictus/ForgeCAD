# Development phases (ForgeCAD product)

Phase specifications for the ForgeCAD product work on this fork. **No phase specs
exist yet** — each phase spec is written at the start of its phase, not before. The
next phase spec will be the M2 workspace-layer design (see `docs/product/ROADMAP.md`).

## Conventions (carried over from the original ForgeCAD project)

Source of the discipline: archived ForgeCAD `AGENTS.md` §5/§9,
`docs/development/SESSION_PROTOCOL.md`, `docs/testing/TEST_STRATEGY.md`
(repo `/home/nmc220/code/ForgeCAD` @ `a19a95b`; disposition in
`docs/decisions/MIGRATION-FROM-FORGECAD.md`).

1. **One phase actively implemented at a time.** A phase may not be considered
   complete until every acceptance criterion is evaluated **PASS / FAIL / NOT
   TESTED** — never classify untested functionality as passing.
2. **Every phase spec contains, before implementation starts:** scope, dependencies,
   implementation tasks, acceptance criteria, automated tests, integration tests,
   performance criteria where applicable, explicit completion status.
3. **Phase completion protocol:** stop feature development → run all verification →
   evaluate every AC → update status docs → write the session handoff → commit →
   stop (the next phase begins in a fresh session).
4. **Honest limitations tracking:** deliberate gaps are recorded, not forgotten
   (this fork inherits SolidCraft's `tests/KNOWN_FAILING_TESTS` gate for the kernel
   and adds product-level tracking in the phase docs).

## Testing methodology (retained principles)

From the archived `docs/testing/TEST_STRATEGY.md` and the assessment's verification
pattern:

- **Truth by numbers:** geometry claims are checked against analytic values or
  measured references (the assessment's exact-volume and volume-band assertions are
  the model; e.g. fillet volume vs `4·(1−π/4)·r²·t` corner-removal formula).
- **Errors are features:** kernel/command failures must surface as structured,
  user-visible errors; hostile input is fuzzed, never guessed around.
- **Headless first:** engine behavior is verified headlessly (CLI/command bridge)
  before UI claims are made.
- **Regressions are permanent:** once a failure is found, it gets a test that stays.
- **Performance is measured:** every performance claim cites a measurement; a >20%
  regression blocks completion (archived `docs/architecture/PERFORMANCE.md`).
- **The regression workflow asset** (planned, M1): a CLI-runnable script exercising
  sketch → extrude → cut → fillet → pattern → parameter edit → recompute → STEP →
  re-import, run on every fork change (comparison §15.3; assessment
  `MECHANICAL_WORKFLOW_TEST.md` is its specification).

## Environment notes (this host, verified)

- Rust toolchain pinned by `rust-toolchain.toml` (1.99.1); `wasm32-unknown-unknown`
  target installed; the full web app compiles for wasm on this aarch64 host.
- Web build: `cd apps/solidcraft-web && trunk build --release --public-url ./`
  (verified in `docs/assessment/BROWSER_VALIDATION.md` §1).
- Headless Chrome on this platform needs `--enable-unsafe-swiftshader` for software
  WebGL (root-caused in `BROWSER_VALIDATION.md` §5); WebGPU cannot initialize in
  headless Chrome here — use a desktop browser for WebGPU checks.