ForgeCAD — Overall Project Roadmap, Current Status, and Asynchronous Execution Plan
Project: ForgeCAD / SolidCraft
Repository: I-am-Invictus/ForgeCAD
Working directory: /home/nmc220/code/solidcraft
Architecture: Rust-first CAD engine, WebAssembly browser application, Three.js visualization
Primary objective: Build a self-hosted, browser-based, Onshape-like parametric CAD system.

1. Product vision
ForgeCAD is intended to become a genuine parametric CAD application, not simply a 3D modeling viewer.
The intended product structure is:
Documents contain one or more Part Studios.
Part Studios contain multiple independent parts/bodies.
Parts share an ordered feature history within their Part Studio.
Sketches, dimensions, features, and dependencies remain editable.
Geometry recomputes when upstream parameters change.
Documents preserve their complete parametric structure through save, close, and reopen.
The core application is Rust-first, with a browser interface using WebAssembly and Three.js.
Assemblies, mates, motion, and collaboration are deliberately deferred. They are not part of the initial product target.
The primary architectural priorities are:
A sound document and Part Studio model.
A capable and reliable geometry kernel.
A constraint-based sketch system.
An editable feature system.
Reliable dependency tracking and recomputation.
Professional engineering workflows.
The first major proof of ForgeCAD will be:
Create a constrained sketch → extrude it → change a sketch dimension → automatically recompute the solid → save → reopen → continue editing.
The roadmap and orchestration strategy should optimize toward this outcome.

2. Current project status
Overall progress
<text>Phase 0 — Technical foundation</text>
<badge color="success">Complete</badge>
<text>Phase 1 — Application foundation</text>
<badge color="warning">In progress</badge>
<text>Phase 2 — Sketching</text>
<badge>Not started</badge>
<text>Phase 3 — Core modeling features</text>
<badge>Not started</badge>
<text>Phase 4 — Multi-body modeling</text>
<badge>Not started</badge>
<text>Phase 5 — Advanced modeling</text>
<badge>Not started</badge>
<text>Phase 6 — Parametric history and dependencies</text>
<badge>Not started</badge>
<text>Phase 7 — Professional CAD UX</text>
<badge>Not started</badge>
<text>Phase 8 — Engineering readiness and release</text>
<badge>Not started</badge>
Phase 0 — Technical foundation
Status: Complete
The initial foundation includes:
Rust workspace and project architecture.
CAD kernel integration and abstraction.
WASM/browser bridge.
Basic geometry operations.
Extrusion and Boolean foundations.
Tessellation.
Structured errors and foundational tests.
The initial kernel choice was truck.
It must be reassessed before advanced modeling. Its suitability for robust B-rep editing, Boolean operations, fillets, chamfers, shelling, and persistent topology references remains an architectural question.
Phase 1 — Application foundation
Status: In progress
Phase 1 turns the geometry engine into a document-oriented CAD application.
Completed and verified work
Work
Status
Phase 1A-T4: Headless engine workspace commands
Committed: 77cc571c
Phase 1B Objective A: Workspace member lifecycle and tree UI
Committed: 1d97263ac2
Phase 1B Objective B: New Workspace, recent workspaces, normal opening, asynchronous presence checks, tab badges
Implemented; previously reviewed
MEDIUM-1: Workspace lookup performance optimization
Implemented and tested
Browser OPFS workspace persistence and asynchronous durability
Implemented and verified

Latest Objective A — OPFS durability hardening
<badge color="success">Complete and verified</badge>
The browser workspace persistence implementation now uses the existing persist_design acknowledgment mechanism.
A successful workspace save means:
Member designs have been persisted to OPFS and acknowledged.
The manifest is persisted only after all member writes succeed.
The manifest write itself receives an acknowledgment.
The workspace is marked clean only after durable persistence.
The control-channel save reply reports success only after the durability boundary.
Verification reported:
scwks tests: 77 passed.
Engine workspace command tests: 13 passed.
IO workspace tests: 1,306 + 31 passed.
Formatting: clean.
Clippy: clean.
WASM: 58 crates built.
Diff hygiene: clean.
Chrome/CDP: 38/38 checks passed, including injected OPFS failures and partial multi-member failures.
All changes were left uncommitted.
The latest reported repository state:
HEAD: 1d97263ac2
11 modified files.
1 untracked locale file.
No reset, checkout, clean, stash, commit, or push performed.
This is the baseline that subsequent workers must preserve.
Next assignment — OPFS collision safety
<badge color="warning">Authorized; completion not yet reported</badge>
The remaining identified workspace storage issue is collision safety.
derive_member_path currently checks the application's VFS view. That view can be stale relative to OPFS.
A file created directly in OPFS after application startup can therefore be missed, allowing a new workspace member to overwrite it.
The next worker assignment is to:
Inspect authoritative OPFS access.
Implement safe asynchronous collision checking.
Preserve native and existing same-session behavior.
Protect against cross-tab races where feasible.
Add regression tests.
Verify behavior in real Chrome.
This is a separate assignment from the completed durability work.
Do not mark Phase 1 complete until this assignment and the remaining Part Studio foundation requirements have been addressed.
Important distinction
Workspace management is not Part Studio implementation.
Workspace infrastructure organizes documents and members. The actual CAD-specific model still needs to be audited.
We must establish that:
A document can contain multiple Part Studios.
Each Part Studio can contain multiple independent bodies.
Body ownership is explicit.
Features and sketches belong to the correct Part Studio.
The complete structure survives persistence and reopening.

3. Full development roadmap
The following roadmap is the functional target. The worker assignments are proposed execution units and should be reconciled with the authoritative repository implementation plan before implementation.
Phase 0 — Technical foundation
Status: Complete
Chunk
Assignment
Status
0.1
Rust workspace and project architecture
Complete
0.2
CAD kernel integration and abstraction
Complete
0.3
WASM/browser bridge
Complete
0.4
Basic geometry, extrusion, Boolean operations, tessellation
Complete
0.5
Structured errors and foundational tests
Complete

Phase 1 — Application foundation
Status: In progress
Chunk
Assignment
Purpose
1.1
Document model and persistence audit
Establish document ownership, serialization, versioning, and recovery
1.2
Part Studio data model
Multiple Part Studios inside one document
1.3
Part/body ownership model
Multiple independent bodies inside one Part Studio
1.4
Workspace engine commands
Complete
1.5
Workspace UI and member lifecycle
Complete
1.6
Workspace open/create and status integration
Implemented; review/commit checkpoint pending
1.7
Browser OPFS persistence
Durability complete; collision safety remains
1.8
Part Studio navigation and UI
Switch between studios and show their contents
1.9
End-to-end document lifecycle
Create, save, close, reopen, and recover a multi-studio document

The exact ordering of 1.1–1.3 must be determined through an audit of the existing implementation and authoritative plan.
Phase 1 exit criteria
A user must be able to:
Create a document.
Create multiple Part Studios.
Create multiple independent bodies inside a Part Studio.
Identify which Part Studio owns each body.
Save the document.
Close and reopen it.
Recover the complete structure without losing ownership or identity.
Phase 2 — Sketching
Status: Not started
Chunk
Assignment
Purpose
2.1
Sketch data model
Entities, constraints, dimensions, planes
2.2
2D sketch viewport
Drawing, snapping, selection, editing
2.3
Geometric constraints
Coincident, horizontal, vertical, parallel, perpendicular
2.4
Dimensional constraints
Length, radius, diameter, angle, distance
2.5
Sketch solver integration
Solve constrained geometry
2.6
Sketch editing UX
Fully, under, and over-constrained feedback
2.7
Sketch persistence and tests
Save/reopen editable sketches

Exit criteria: A user can create a sketch, constrain it, dimension it, edit it, and reopen it without losing its parametric definition.
Phase 3 — Core modeling features
Status: Not started
Chunk
Assignment
Purpose
3.1
Extrude
Create solids from sketches
3.2
Revolve
Create solids from profiles and axes
3.3
Cut and Boolean features
Remove and combine material
3.4
Linear and circular patterns
Repeat features
3.5
Hole feature
Engineering hole definitions
3.6
Feature property panels
Editable dimensions and settings
3.7
Feature-to-sketch integration
Features reference actual sketches
3.8
Modeling interaction UX
Preview, confirmation, error handling

Exit criteria: A user can create a constrained sketch, extrude it, modify dimensions, and produce a useful solid model.
Basic feature history and dependency tracking must be introduced as needed to support these features. Do not create a throwaway feature system that must later be replaced.
Phase 4 — Multi-body modeling
Status: Not started
Chunk
Assignment
Purpose
4.1
Multiple body creation
Independent solid bodies
4.2
Body visibility and selection
Show, hide, select, isolate
4.3
Boolean body operations
Union, subtract, intersect
4.4
Body ownership and feature scope
Determine which bodies features affect
4.5
Multi-body feature references
Use one body to create or modify another
4.6
Body lifecycle
Rename, delete, reorder, suppress
4.7
Multi-body persistence
Save and reopen the complete model

Exit criteria: A Part Studio contains multiple independently selectable and editable bodies with shared feature history.
Major architecture checkpoint
Before advanced modeling, reassess the geometry kernel.
Evaluate:
B-rep editing.
Boolean reliability.
Fillets and chamfers.
Shelling.
Persistent topology references.
Error handling and recomputation.
WASM compatibility and performance.
If the kernel is unsuitable, evaluate alternatives or a hybrid architecture before investing heavily in advanced features.
Phase 5 — Advanced modeling
Status: Not started
Chunk
Assignment
Purpose
5.1
Fillet
Round edges
5.2
Chamfer
Bevel edges
5.3
Shell
Hollow solids
5.4
Sweep
Sweep profiles along paths
5.5
Loft
Create solids between profiles
5.6
Advanced patterns
Feature/body patterning
5.7
Draft and engineering features
Expand practical modeling capability

The exact order depends on kernel capabilities.
Phase 6 — Parametric history and dependencies
Status: Not started
Chunk
Assignment
Purpose
6.1
Feature timeline
Ordered feature history
6.2
Dependency graph
Track sketch and feature references
6.3
Recompute engine
Rebuild downstream features
6.4
Parameter editing
Change dimensions and regenerate
6.5
Rollback and suppression
Edit earlier history
6.6
Error propagation
Identify failed or invalid features
6.7
Persistent references
Maintain references to faces, edges, vertices
6.8
History persistence
Save and restore editable feature tree

Some basic history and dependencies must exist earlier to support Phase 3.
Phase 6 makes the system robust and general.
Phase 7 — Professional CAD UX
Status: Not started
Chunk
Assignment
Purpose
7.1
Selection and highlighting
Faces, edges, vertices, bodies
7.2
View controls
Camera, projection, orientation cube
7.3
Measurement tools
Distances, angles, radii
7.4
Feature tree polish
Search, selection, contextual actions
7.5
Properties and inspector
Consistent editable feature controls
7.6
Keyboard shortcuts
CAD-style workflow efficiency
7.7
Performance
Large models and complex feature trees
7.8
Undo/redo and interaction polish
Reliable editing experience

Basic interaction is required earlier. This phase brings it to professional quality.
Phase 8 — Engineering readiness and release
Status: Not started
Chunk
Assignment
Purpose
8.1
STEP export/import
Engineering interchange
8.2
STL export
3D printing
8.3
DXF export
2D geometry exchange
8.4
Mass properties
Volume, area, mass, center of mass
8.5
Configurations
Parameter-driven variants
8.6
Drawings
2D engineering documentation
8.7
Validation
Geometry and document integrity
8.8
Reliability and recovery
Crash recovery, backups, migration
8.9
Release packaging
Installation, updates, documentation

Assemblies, mates, motion, and collaboration remain deferred.

4. New development strategy: asynchronous orchestration
The development process should evolve from sequential worker prompting into dependency-aware asynchronous execution.
The orchestrator should operate as a project execution manager.
It should understand:
The complete roadmap.
Current repository state.
Completed assignments.
Active assignments.
Dependencies between assignments.
Worker capabilities and availability.
Required verification gates.
Integration risks.
Human approval requirements.
It should dispatch independent assignments concurrently, collect their results, and advance work only when prerequisites are satisfied.
4.1 Orchestration architecture
Use four logical responsibilities.
A. Lead orchestrator
The lead orchestrator owns the roadmap and execution state.
Responsibilities:
Read the authoritative implementation plan.
Maintain the current project status.
Break work into bounded assignments.
Identify dependencies.
Determine which assignments can run concurrently.
Dispatch tasks to available workers.
Monitor worker progress and detect stalls.
Review completion reports.
Coordinate integration.
Decide when a phase exit gate is satisfied.
Stop for human approval when architectural decisions are required.
The lead should not spend most of its inference budget implementing every feature itself.
Its main responsibility is directing and validating the work.
B. Implementation workers
Implementation workers receive bounded engineering assignments.
Each worker should:
Inspect the repository before changing code.
Read relevant AGENTS.md instructions.
Read the authoritative implementation plan.
Understand its assigned scope.
Implement only that scope.
Add tests.
Run relevant verification.
Report exact changed files and results.
Stop after the assignment.
Workers must not independently advance to subsequent phases.
C. Review and verification workers
These workers provide independent review.
Potential assignments:
Architecture review.
Code correctness review.
Security and data integrity review.
Performance review.
Test coverage review.
Browser integration verification.
Kernel capability evaluation.
Review workers should normally be read-only.
They should report findings with severity, evidence, affected files, and recommended action.
D. Integration coordinator
The integration coordinator handles work produced by multiple workers.
Responsibilities:
Verify branch/worktree isolation.
Detect conflicting changes.
Reconcile interfaces.
Integrate completed assignments.
Run combined tests.
Resolve integration failures.
Produce a coherent handoff.
The lead orchestrator can perform this role initially, but it should remain a distinct responsibility.

5. Asynchronous execution rules
The most important orchestration rule:
Parallelize independent investigation and implementation, not dependent architectural decisions or conflicting edits.
5.1 Work that can run concurrently
Examples of suitable parallel assignments:
Assignment A
Assignment B
Why parallelism is safe
Audit document serialization
Audit geometry kernel capabilities
Separate investigation
Audit Part Studio data model
Audit browser storage architecture
Separate investigation
Review sketch solver candidates
Benchmark geometry kernel operations
Independent research
Inspect current UI navigation
Review engine document ownership
Separate code areas
Add isolated tests
Perform read-only architecture review
Limited overlap

These should initially be read-only investigations whenever the architecture is not yet established.
5.2 Work that should remain sequential
Examples:
Defining the document data model before implementing dependent serialization.
Defining Part Studio ownership before implementing body ownership.
Establishing sketch entities before implementing constraints.
Establishing sketch solving before relying on constrained geometry for features.
Establishing feature references before implementing general recomputation.
Establishing topology reference behavior before advanced features rely on it.
Do not dispatch dependent implementation tasks simultaneously merely to increase worker utilization.
5.3 Worktree isolation
For concurrent implementation:
Prefer separate Git worktrees or isolated branches.
Give each worker explicit file and module ownership.
Avoid multiple workers modifying the same central interfaces.
Do not let two workers independently modify shared serialization structures.
Integrate and test at defined checkpoints.
If worktree isolation is unavailable, limit concurrent code-writing workers to genuinely separate areas.
Never allow two workers to mutate the same working tree concurrently without an explicit coordination mechanism.
5.4 Dependency graph
Every assignment should declare:
Assignment ID.
Phase and chunk.
Objective.
Prerequisites.
Expected deliverables.
Files or subsystems likely to change.
Verification requirements.
Whether it can run in parallel.
Whether it requires human approval.
The orchestrator should use this information to determine which tasks are ready.
A task is ready only when its prerequisites are satisfied.

6. Proposed orchestration execution sequence
Stage 1 — Finish current workspace infrastructure
<badge color="warning">Current priority</badge>
Complete OPFS collision safety.
Review the complete Phase 1B working tree.
Run combined regression and browser verification.
Resolve outstanding review findings.
Commit the completed Phase 1B work as a logical unit, with an explicit review and authorization checkpoint.
The Objective A durability work is complete. Do not reopen it unless Objective B integration exposes a genuine regression.
Stage 2 — Parallel Phase 1 architecture audits
Once workspace collision safety is complete, dispatch several read-only audits concurrently.
Audit A — Document architecture
Determine:
How documents are represented.
How document identity is managed.
How serialization works.
Whether versioning and recovery are supported.
Whether multiple Part Studios are supported structurally.
Which parts of the existing design must change.
Audit B — Part Studio and body architecture
Determine:
Whether Part Studios exist as first-class entities.
Whether a document can contain multiple studios.
Whether bodies belong explicitly to a Part Studio.
Whether multiple bodies are supported.
Whether feature ownership and scope are represented.
Whether persistence preserves these relationships.
Audit C — Geometry kernel capabilities
Evaluate the existing truck integration against:
Sketch/profile consumption.
Extrusion and revolve.
Boolean operations.
B-rep manipulation.
Fillets and chamfers.
Shelling.
Persistent topology references.
WASM compatibility.
Performance.
Do not change the kernel during this audit.
Audit D — Browser and application architecture
Determine:
How engine state maps to browser UI.
How document and Part Studio navigation should work.
Which components currently own document state.
Whether the existing UI architecture supports multiple Part Studios.
Which UI elements will need to be introduced.
Audit E — Test and persistence architecture
Determine:
How document structures are serialized.
How persistence tests are organized.
Whether migration/versioning tests exist.
How browser lifecycle tests are implemented.
What end-to-end acceptance tests are missing.
Audit integration
The lead orchestrator should consolidate these reports into one architecture assessment.
Do not start multiple competing implementations before resolving conflicting architectural findings.
Stage 3 — Complete Part Studio foundation
Use the audit results to produce a concrete implementation plan.
Likely assignments:
Document model changes.
Part Studio data model.
Body ownership model.
Serialization and migration.
Part Studio engine commands.
Part Studio navigation and UI.
Multi-body visibility and selection foundations.
End-to-end save/reopen lifecycle.
Parallelize isolated implementation only after the shared data model and interfaces are approved.
Stage 4 — Begin sketching
Once Phase 1 exit criteria pass:
Sketch data model.
Sketch viewport.
Geometric constraints.
Dimensional constraints.
Solver integration.
Sketch editing UX.
Persistence and tests.
The sketch solver and data model are major architectural decisions. Have the lead orchestrator review those designs before broad implementation begins.
Stage 5 — First complete modeling workflow
Build the first useful end-to-end CAD workflow:
Create a sketch.
Add geometric constraints.
Add dimensions.
Solve the sketch.
Extrude it.
Change a dimension.
Recompute the solid.
Save.
Reopen.
Continue editing.
This is the first major product milestone.
Stage 6 — Expand modeling capabilities
Continue through:
Revolve.
Cut and Boolean features.
Patterns.
Holes.
Multi-body operations.
Advanced modeling.
Parametric history and dependencies.
Kernel limitations must be addressed before committing to advanced modeling implementations.
Stage 7 — Engineering readiness
Implement professional UX, interchange formats, mass properties, configurations, drawings, validation, recovery, and release packaging.

7. Standard worker assignment contract
Every worker task should use a common structure.
Assignment header
Assignment ID.
Phase/chunk.
Priority.
Objective.
Dependencies.
Parallelization eligibility.
Expected scope.
Required execution behavior
Inspect current repository state.
Read authoritative documentation.
Inspect relevant code before designing changes.
State the implementation approach.
Implement only the authorized scope.
Add regression tests.
Run relevant gates.
Review the diff.
Report completion and remaining risks.
Stop.
Completion report
Every worker must report:
What changed.
Files modified.
Architecture decisions.
Tests added.
Commands executed.
Actual results.
Known failures.
Remaining risks.
Whether the work is ready for integration.
A worker must never claim success based on a command it did not execute.
Failure and stall handling
The orchestrator must detect:
Repeated reasoning without tool execution.
Repeated identical tool calls.
Lack of measurable progress.
Unexpected scope expansion.
Excessive token/context consumption.
Unresolved architectural ambiguity.
If a worker becomes stuck:
Stop the worker.
Preserve its working tree.
Capture its last useful output.
Start a recovery session with a concise state handoff.
Do not restart implementation blindly.
A worker should not consume its entire context window narrating a decision to execute a simple command.

8. Orchestrator scheduling and autonomy
The goal is to increase throughput without sacrificing engineering correctness.
The orchestrator should manage a persistent task queue with states such as:
backlog
ready
dispatched
running
blocked
review
integration
verified
complete
Each task should have a clear owner and status.
What the orchestrator may do autonomously
Read the roadmap and repository.
Conduct read-only investigations.
Create bounded task assignments.
Dispatch independent audits.
Dispatch approved implementation tasks.
Monitor workers.
Collect reports.
Run non-destructive verification.
Prepare integration recommendations.
Identify dependency blockers.
Recommend the next task.
What requires lead approval
Changing foundational data models.
Replacing the CAD kernel.
Changing persistence formats.
Breaking public or engine APIs.
Large cross-cutting refactors.
Changing the authoritative implementation plan.
Advancing a phase when its exit criteria have not passed.
Committing or pushing unless explicitly authorized.
The orchestrator should be able to keep independent work moving without asking for permission after every small operation.
However, it must not make irreversible architectural decisions independently.

9. Project milestones
Milestone
Scope
Definition of success
1. Application foundation
Phase 0–1
Multi-studio, multi-body documents persist and reopen
2. First usable CAD
Phase 2–3
Constrained sketch and editable extrusion
3. Useful multi-body CAD
Phase 4
Multiple independently editable bodies
4. Parametric CAD
Phase 5–6
Feature history, dependencies, recomputation
5. Engineering-ready CAD
Phase 7–8
Professional interaction and engineering workflows

The estimated workload remains approximately 40–55 substantial worker-agent assignments, depending on how tasks are grouped and what the architecture audits reveal.
Do not assign calendar estimates yet. The kernel evaluation and first complete parametric workflow will provide a much better indication of remaining effort.

10. Immediate priorities
The next execution sequence is:
Finish OPFS collision safety.
Review and integrate the complete Phase 1B changes.
Commit Phase 1B at a logical checkpoint.
Dispatch the five parallel Phase 1 architecture audits.
Consolidate findings into an approved Part Studio implementation design.
Implement the remaining Part Studio and multi-body foundations.
Verify Phase 1 exit criteria.
Begin Phase 2 sketching.
The orchestrator should begin managing this sequence as a dependency-aware task graph rather than a purely sequential conversation.

11. Strategic priority
Do not spend excessive time polishing workspace infrastructure beyond its acceptance criteria.
The major engineering risks are:
Whether the geometry kernel can support the required operations.
Whether the sketch solver can produce reliable constrained geometry.
Whether features can reference stable geometry.
Whether dependencies can recompute correctly.
Whether users can edit an earlier feature without corrupting downstream geometry.
These are more consequential than incremental workspace UI improvements.
The entire roadmap should optimize toward one result:
A user creates a constrained sketch, extrudes it, changes a dimension, sees the solid recompute correctly, saves the document, reopens it, and continues editing the same parametric model.
That is the first definitive proof that ForgeCAD is becoming a real parametric CAD application.

12. Instructions for the orchestration layer
Treat this document as the high-level product roadmap and execution policy.
The repository's authoritative implementation plan remains the source of truth for detailed technical decisions and implementation requirements.
The orchestrator must:
Read this roadmap.
Read the authoritative repository plan.
Inspect the actual Git state.
Reconcile differences between documented status and code.
Build a dependency-aware task graph.
Identify tasks that can run concurrently.
Dispatch bounded work to available agents.
Track progress and verification.
Integrate work at controlled checkpoints.
Report project status and recommend the next safe assignments.
Do not blindly assume roadmap status is accurate. Verify completion from repository evidence, tests, and review reports.
Do not let agents independently advance phases.
The lead orchestrator owns sequencing, architecture coordination, and phase exit decisions. Workers own their assigned implementation tasks.
The intended result is a development process where multiple agents can make useful progress asynchronously while the overall application remains architecturally coherent, testable, and under controlled direction.

Roadmap Update — Manual Acceptance Gates and Testing Checkpoints
Purpose
Integrate mandatory manual acceptance testing into the existing ForgeCAD development roadmap.
The orchestration system should execute development tasks asynchronously wherever possible, but major functional milestones must include a stable, testable browser build and an explicit human approval checkpoint.
Do not replace or restructure the existing roadmap. Extend it with the acceptance gates defined below, including dependencies, test procedures, reporting requirements, and approval status.
1. Manual acceptance gates
Introduce the following checkpoints into the existing roadmap.
Gate
Milestone
Required manual verification
M1
Workspace persistence and collision safety
Create workspaces, add members, save, reload, verify data integrity, and test collision rejection without overwriting files.
M2
Part Studio foundation
Create multiple Part Studios, switch between them, create independent bodies, save, reopen, and verify ownership.
M3
Basic sketching
Draw, select, modify, and delete lines, rectangles, circles, and other supported sketch geometry.
M4
Sketch constraints
Apply geometric and dimensional constraints; edit dimensions; verify correct geometry updates and solver behavior.
M5
Initial solid modeling
Extrude sketches into solids, edit extrusion parameters, and verify generated geometry.
M6
Parametric recomputation
Change sketch dimensions, rebuild dependent solids, save, reopen, and verify continued editability.
M7
Multi-body modeling
Create and independently modify multiple bodies within one Part Studio; test Boolean operations and visibility.
M8
Advanced modeling
Test fillets, chamfers, and other implemented advanced modeling features using representative geometry.
M9
Feature history and dependencies
Edit, reorder, suppress, and restore features; verify dependency recomputation and error handling.
M10
Professional CAD usability
Test selection, navigation, keyboard shortcuts, undo/redo, and general modeling workflow efficiency.
M11
Engineering readiness
Test import/export, geometry integrity, persistence, recovery, and complete end-to-end modeling workflows.

These checkpoints are functional milestones, not necessarily entire development phases.
For example, M6 must occur as soon as the minimum dependency/recompute infrastructure supports the complete workflow, even if the broader feature-history phase remains unfinished.
2. Required behavior at each checkpoint
When a milestone reaches its acceptance gate, the orchestrator must:
Complete all required implementation tasks.
Run relevant unit, integration, regression, and browser tests.
Integrate the approved implementation branches into a stable candidate build.
Record the exact Git revision, build configuration, and test environment.
Prepare a manual testing checklist.
Report known defects, limitations, and unimplemented functionality.
Mark the milestone AWAITING_MANUAL_ACCEPTANCE.
Stop dispatching dependent implementation tasks until the user provides an explicit decision.
The orchestrator must not interpret successful automated tests, elapsed time, or silence as manual approval.
3. Manual testing package
For every gate, generate a concise acceptance package containing:
Milestone: M1–M11
Build: Git revision, browser URL or launch instructions, and relevant environment information.
Implemented functionality: What is available for testing.
Manual test procedure: Typically 5–15 numbered actions with clear expected results.
Persistence tests: Where relevant, include save, close, reload, and continued editing.
Failure tests: Where relevant, include invalid inputs, failed operations, collision handling, and recovery.
Automated verification: Commands executed, results, and any outstanding failures.
Known limitations: Clearly distinguish intentional scope exclusions from defects.
Acceptance decision: Awaiting approval, approved, or rejected.
Manual testing instructions must use actual implemented functionality. Do not invent UI controls, commands, or capabilities that do not exist.
4. Approval and rejection handling
Maintain a persistent acceptance status for each milestone:
NOT_READY
READY_FOR_TEST
AWAITING_MANUAL_ACCEPTANCE
APPROVED
REJECTED
RETEST_REQUIRED
On approval:
Record the approval and associated Git revision.
Unlock dependent tasks.
Preserve the acceptance report and test evidence.
Continue normal asynchronous execution.
On rejection:
Record the observed failure.
Create bounded corrective tasks.
Assign implementation and verification workers.
Rebuild and rerun automated tests.
Return the milestone to manual testing.
Do not unlock dependent tasks until approval.
If code changes after approval materially affect the tested functionality, determine whether the gate requires regression testing or renewed manual acceptance.
5. Asynchronous execution while awaiting approval
A pending manual gate must not unnecessarily idle the entire worker fleet.
The orchestrator may continue:
Independent read-only architecture audits.
Documentation and test planning.
Nonconflicting research.
Implementation tasks that do not depend on the pending milestone.
Work in isolated Git worktrees with explicitly defined ownership and dependencies.
The orchestrator must not:
Advance dependent milestones without approval.
Modify the stable candidate build while it is being tested.
Merge unverified changes into the candidate under review.
Automatically approve manual gates.
Allow concurrent workers to modify the same files without coordination.
Maintain a dependency graph so unrelated work can continue safely.
6. Current project position
The current development sequence should be:
Finish OPFS collision safety (Objective B).
Integrate the completed workspace durability changes with collision protection.
Complete automated regression and browser verification.
Prepare the M1 manual acceptance package.
Stop dependent development and request manual testing.
Continue independent Part Studio architecture audits asynchronously.
Incorporate manual feedback and obtain M1 approval.
Proceed with Part Studio implementation and prepare M2.
Do not assume Objective B is complete until its implementation and verification results have been reviewed.
Do not commit or push changes without the user's explicit authorization.
7. Priority acceptance workflow
The most important early proof point is M6.
The required end-to-end workflow is:
Create a document.
Create a Part Studio.
Create a sketch on a plane.
Draw and dimension a profile.
Apply appropriate constraints.
Extrude the profile into a solid.
Return to the sketch and change a dimension.
Recompute the dependent solid.
Verify that the resulting geometry reflects the change.
Save the document.
Close and reopen it.
Continue editing the same sketch and feature history.
M6 cannot be approved unless the complete workflow functions without manual data repair or recreating lost features.
This workflow should also become a permanent automated end-to-end regression test where technically feasible.
8. Required updates to the orchestration plan
Update the existing asynchronous execution architecture to include:
Acceptance gates as first-class dependency-graph nodes.
Persistent milestone approval state.
Stable build identification.
Manual testing package generation.
Approval and rejection handling.
Corrective-task generation.
Gate-aware task scheduling.
Regression-triggered revalidation.
Preservation of test evidence and user feedback.
Keep the existing roles for the lead orchestrator, implementation workers, verification workers, and integration coordinator.
The lead orchestrator is responsible for ensuring that no dependent milestone proceeds past an unapproved manual gate.
9. Completion criteria
This roadmap update is complete when:
All 11 manual gates are mapped to the existing development milestones.
Each gate has objective pass/fail criteria.
The dependency graph identifies which tasks are blocked by each gate.
The orchestration plan specifies how manual approval is requested and recorded.
Independent asynchronous work can continue while a gate is pending.
The current next checkpoint is explicitly identified as M1.
The authoritative implementation plan remains consistent with the updated roadmap.
This update is planning work only. Do not begin unrelated feature implementation or change the CAD architecture as part of adding these acceptance checkpoints.

