//! The open `.scwks` workspace: the manifest the window holds while a workspace is open, the
//! member tabs on top of the headless `workspace.*` commands, and the member lifecycle, save and
//! close flows the window orchestrates over them.
//!
//! The engine holds no workspace state (`solidcraft_engine`'s `cmd/workspace.rs`): its commands
//! are stateless file operations that name the workspace by path. The window orchestrates here —
//! it reads the manifest through `workspace.open`, holds it beside the design tabs (`documents`),
//! and opens members as ordinary tabs, the way it answers `document.list` / `document.activate`
//! for the tabs the engine cannot see (`crate::documents`). No workspace state enters the
//! `Session`.
//!
//! The manifest file is the truth: every member operation runs through the engine's commands,
//! which write the manifest immediately (the architecture's structural-changes-are-immediate-
//! writes rule, §4.7/§8.2), and the held state is refreshed from their replies. Saving a
//! workspace saves the member designs first through the existing save-all answer, then writes
//! the manifest; closing runs the existing close prompts for unsaved member designs and forgets
//! the workspace when that flow finishes.
//!
//! A workspace that has never been saved exists in the window alone: `workspace.new` without a
//! path holds its manifest in memory (architecture §7: "create an in-memory workspace (no file
//! yet); tree appears"), member operations edit that held manifest through the record's own rules
//! ([`solidcraft_engine::workspace`]: ids, names, limits, the active member), and the first Save —
//! the Save As picker, or a `path` — saves the member designs, makes each member's path whole
//! against the chosen folder by the one rule every link follows
//! ([`solidcraft_engine::cmd::stored`]), validates and writes the manifest atomically. Only after
//! the write succeeds does the workspace take a backing path and live the file-backed life above;
//! a refusal or a failure leaves it unsaved, with its members and open tabs as they were.
//!
//! Named `scwks` after the file format it manages: this crate's `workspace.rs` is the ribbon's
//! panel-layout workspaces (the Render and Drawing pages, plugin workspaces), a different concept.

use solidcraft_engine::Session;
use solidcraft_engine::workspace::{FORMAT_V1, Member as ManifestMember, MemberKind, Metadata, Workspace as Manifest, ids};

use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};

use crate::SolveApp;
use crate::documents::Answer;
use crate::ui_kit;

/// One member as the open workspace holds it: what `workspace.open` reports per member.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Member {
    /// The member's id, 13 characters of Crockford base32 as the manifest writes it.
    pub id: String,
    /// What kind of file the member is: `part_studio`, `assembly` or `drawing`.
    pub kind: String,
    /// The display name inside the workspace.
    pub name: String,
    /// The member's file made whole against the workspace folder, or `None` while it has none.
    pub path: Option<String>,
    /// Whether the member's file is on disk now; false with no file or a missing one.
    pub exists: bool,
}

/// The `workspace.open` result as the window reads it: the manifest as read and validated, with
/// each member's file presence. The engine's result type is serialise-only, so the window reads
/// the fields it needs rather than holding the engine's schema type.
#[derive(Deserialize)]
struct OpenReply {
    id: String,
    name: String,
    #[serde(default)]
    active: Option<String>,
    #[serde(default)]
    members: Vec<Member>,
    #[serde(default)]
    missing: Vec<String>,
}

/// The workspace open in the window. Held on [`SolveApp`] beside `docs`; `None` when no workspace
/// is open. The manifest file is the truth: member operations run through the engine's
/// `workspace.*` commands and this state is refreshed from their results, so the window never
/// edits a manifest the engine has not written.
pub struct OpenWorkspace {
    /// The `.scwks` file the workspace was opened from, or `None` while it has never been saved.
    pub path: Option<String>,
    /// The workspace's saved identity, kept across Save As and moves.
    pub id: String,
    /// The workspace's name.
    pub name: String,
    /// The members in display order.
    pub members: Vec<Member>,
    /// The member shown last when the workspace was saved, or `None`.
    pub active: Option<String>,
    /// The names of the members whose files are not on disk, as `workspace.open` reports them;
    /// reported at open, not fatal. Each member's own `exists` flag is the per-member truth.
    pub missing: Vec<String>,
    /// True once the manifest holds changes the file does not yet reflect. A member operation runs
    /// through the engine and writes the manifest at once, so for a workspace saved to a file this
    /// stays false; it is only true while the workspace has never been saved (no file to write to).
    /// Unsaved member designs are not this flag's business — see [`OpenWorkspace::is_dirty`].
    pub dirty: bool,
    /// True while a close of this workspace is under way: its member tabs are going through the
    /// close prompts, and the workspace is forgotten once that flow finishes (or un-set if it is
    /// cancelled). See [`close_flow_finished`] and [`close_flow_aborted`].
    pub closing: bool,
    /// True while the closing question for a workspace that has never been saved stands: the
    /// workspace asks Save / Don't Save / Cancel before it goes, and the close runs only from the
    /// answer ([`answer_workspace_close`]). [`close_workspace`] raises it; every answer clears it.
    pub close_pending: bool,
    /// The member whose removal question stands: the tree asks before a member leaves the
    /// workspace, and the member goes only from the answer ([`remove_member_prompt`]). Its design
    /// file is never deleted (§4.5). [`request_remove_member`] raises it; every answer clears it.
    pub remove_pending: Option<String>,
    /// Member-file presence checks in flight, off the window thread (the Start page's recent files
    /// are checked the same way, [`crate::home`]): a stat of a slow or disconnected drive must not
    /// hold up the frame. Each answer carries the generation it was asked for.
    #[cfg(not(target_arch = "wasm32"))]
    check_rx: Vec<std::sync::mpsc::Receiver<(u64, Vec<(String, bool)>)>>,
    /// Bumped whenever the held member set or their files change (a member operation, a save): a
    /// check's answer from an older generation is dropped, so a stale result never overwrites the
    /// newer truth the manifest and the engine's commands give.
    check_generation: u64,
    /// Member ids whose presence the current generation has settled, asked for or answered: a
    /// member is not asked again until the generation moves on, so an open workspace does not stat
    /// the same files every frame.
    checked: std::collections::HashSet<String>,
}

impl OpenWorkspace {
    /// Open the workspace saved in `path`: read and validate its manifest with the headless
    /// `workspace.open` command, hold it beside the design tabs, and open the active member's
    /// design in a tab when it has a file on disk. A member whose file is missing is listed, not
    /// opened, and the rest of the workspace stays usable; a manifest that will not read is an
    /// error and nothing is held. `params` go to the engine command unchanged, so its contract
    /// validates them as it always has; `path` names the workspace file for the window state.
    /// Returns the reply the command gave, so the window and a headless caller answer alike.
    pub fn open(app: &mut SolveApp, path: &str, params: &Value) -> Result<Value, String> {
        // One workspace is open at a time. Another one is refused — the way `workspace.new`
        // refuses while one is open — rather than dropping the open workspace and its member tabs
        // unasked. The one already open at this very path is re-read in place: the manifest file is
        // the truth, and the open member tabs are the same workspace's, so the active member's
        // `doc.open` reuse switches to its tab instead of duplicating it.
        if let Some(w) = app.scwks.as_ref()
            && let Some(open_path) = w.path.as_deref()
            && !crate::documents::same_path(open_path, path)
        {
            return Err("close the open workspace before opening another".to_string());
        }
        let reply = app.session.execute("workspace.open", params).map_err(|e| e.to_string())?;
        let state = Self::from_reply(path, &reply)?;
        let active = state.active.clone();
        app.scwks = Some(state);
        // A workspace a user opens is recent, the way a design is: the Start page lists it and
        // opens it again from there.
        app.home.add_recent(path);
        // The active member opens when it has a file on disk; one that does not is already listed
        // in `missing`, and a member that fails to open is reported, not fatal to the workspace.
        if let Some(id) = active
            && app.scwks.as_ref().is_some_and(|w| w.members.iter().any(|m| m.id == id && m.exists && m.path.is_some()))
            && let Err(e) = Self::open_member(app, &id)
        {
            app.set_status(e, true);
        }
        // The workspace is shown: the File / Start page steps aside, as showing a design does.
        app.home.open = false;
        Ok(reply)
    }

    /// The state for the workspace at `path`, from the `workspace.open` reply.
    fn from_reply(path: &str, reply: &Value) -> Result<OpenWorkspace, String> {
        let opened: OpenReply = serde_json::from_value(reply.clone()).map_err(|e| format!("workspace.open: {e}"))?;
        Ok(OpenWorkspace {
            path: Some(path.to_string()),
            id: opened.id,
            name: opened.name,
            members: opened.members,
            active: opened.active,
            missing: opened.missing,
            dirty: false,
            closing: false,
            close_pending: false,
            remove_pending: None,
            #[cfg(not(target_arch = "wasm32"))]
            check_rx: Vec::new(),
            check_generation: 0,
            checked: std::collections::HashSet::new(),
        })
    }

    /// The held member set or their files have changed: a presence check asked for before this must
    /// not overwrite what is held now, and every member is asked for again.
    fn bump_check(&mut self) {
        self.check_generation += 1;
        self.checked.clear();
    }

    /// Open the member's design in a tab — or switch to the tab it is already open in, as
    /// `doc.open` does — and make it the active member. A member with no file, or a file not on
    /// disk, is refused and nothing opens.
    pub fn open_member(app: &mut SolveApp, id: &str) -> Result<(), String> {
        let member = app
            .scwks
            .as_ref()
            .and_then(|w| w.members.iter().find(|m| m.id == id))
            .cloned()
            .ok_or_else(|| "no member with that id in the open workspace".to_string())?;
        let path = member.path.clone().ok_or_else(|| "that member has no file yet".to_string())?;
        if !member.exists {
            return Err("that member's file is not on disk".into());
        }
        // `doc.open` with `new_tab` opens the design in a tab of its own, or switches to the tab it
        // is already open in; the engine reads the file, so one that vanished since the open is
        // reported there. The member becomes the shown design.
        app.run("doc.open", json!({"path": path, "new_tab": true}))?;
        if let Some(w) = app.scwks.as_mut() {
            w.active = Some(id.to_string());
        }
        Ok(())
    }

    /// Whether the member's design is open in a tab, by its file.
    pub fn member_open(app: &SolveApp, member: &Member) -> bool {
        member.path.as_deref().is_some_and(|path| crate::documents::uses_file(app, path))
    }

    /// Whether the workspace holds changes its file does not: manifest changes not yet written
    /// (only possible while it has never been saved), or an open member tab with unsaved changes.
    /// This is the live question the tree and a closing prompt ask; [`OpenWorkspace::dirty`] is
    /// only the manifest half, and stays false for a workspace saved to a file.
    pub fn is_dirty(&self, app: &SolveApp) -> bool {
        if self.dirty {
            return true;
        }
        self.members.iter().any(|m| {
            m.path.as_deref().is_some_and(|path| crate::documents::session_at(app, path).is_some_and(|s| s.is_dirty() && !s.unchanged_import()))
        })
    }
}

/// Ask, off the window thread, whether each member's file is on disk now: a stat of a slow or
/// disconnected drive must not hold up the frame, the way the Start page's recent files are
/// ([`crate::home`]). A member the current generation has settled —
/// asked for or answered — is not asked again, so an open workspace does not stat the same files
/// every frame; the generation moves on when the member set or their files change
/// ([`OpenWorkspace::bump_check`]), and an answer from an older generation is dropped, so a stale
/// result never overwrites the newer truth the manifest gives. The browser's files are in memory,
/// so there they are looked up here; no thread wakes the page.
pub(crate) fn ask_member_presence(app: &mut SolveApp, ctx: &egui::Context) {
    // What to ask: members with a file whose presence the current generation has not settled.
    let todo: Vec<(String, String)> = app.scwks.as_ref().map_or(Vec::new(), |w| {
        w.members
            .iter()
            .filter(|m| m.path.is_some() && !w.checked.contains(&m.id))
            .map(|m| (m.id.clone(), m.path.clone().unwrap_or_default()))
            .collect()
    });
    #[cfg(not(target_arch = "wasm32"))]
    {
        if !todo.is_empty() {
            if let Some(w) = app.scwks.as_mut() {
                for (id, _) in &todo {
                    w.checked.insert(id.clone());
                }
            }
            let generation = app.scwks.as_ref().map_or(0, |w| w.check_generation);
            let (tx, rx) = std::sync::mpsc::channel();
            let wake = ctx.clone();
            let spawned = std::thread::Builder::new().name("workspace-members".into()).spawn(move || {
                let answers: Vec<(String, bool)> = todo.into_iter().map(|(id, path)| (id, solidcraft_engine::io::vfs::exists(&path))).collect();
                if tx.send((generation, answers)).is_err() {
                    return;
                }
                wake.request_repaint();
            });
            if spawned.is_ok()
                && let Some(w) = app.scwks.as_mut()
            {
                w.check_rx.push(rx);
            }
        }
        // Answers: kept only while their generation is the held one; a stale one is dropped with
        // its receiver, and a member whose file moved on since is asked again by the next generation.
        let mut answers: Vec<(String, bool)> = Vec::new();
        if let Some(w) = app.scwks.as_mut() {
            let generation = w.check_generation;
            w.check_rx.retain_mut(|rx| match rx.try_recv() {
                Ok((asked, result)) => {
                    if asked == generation {
                        answers.extend(result);
                    }
                    false
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => true,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => false,
            });
        }
        if !answers.is_empty() {
            apply_presence(app, &answers);
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = ctx;
        if !todo.is_empty() {
            let answers: Vec<(String, bool)> = todo.iter().map(|(id, path)| (id.clone(), solidcraft_engine::io::vfs::exists(path))).collect();
            if let Some(w) = app.scwks.as_mut() {
                for (id, _) in &answers {
                    w.checked.insert(id.clone());
                }
            }
            apply_presence(app, &answers);
        }
    }
}

/// Fold presence answers into the held workspace: each member's own flag, and the missing names
/// the tree and the tabs read. A member gone from the manifest since the answer was asked for is
/// skipped — the generation guard usually drops such an answer whole.
fn apply_presence(app: &mut SolveApp, answers: &[(String, bool)]) {
    let Some(w) = app.scwks.as_mut() else { return };
    for (id, there) in answers {
        if let Some(m) = w.members.iter_mut().find(|m| &m.id == id) {
            m.exists = *there;
        }
    }
    w.missing = w.members.iter().filter(|m| !m.exists).map(|m| m.name.clone()).collect();
}

/// The open workspace's member for a design file's path, by the one rule paths are compared by
/// ([`crate::documents::same_path`]): `None` when no workspace is open or the file is not a member.
/// A member's tab holds the member's path verbatim — the engine opens it from the manifest — so the
/// members are matched as text first, and that answers without asking the disk; the scan below
/// still decides the spellings that are one file only on disk (a symlink, a case, a `.`).
pub(crate) fn member_at_path(app: &SolveApp, path: &str) -> Option<Member> {
    let members = &app.scwks.as_ref()?.members;
    if let Some(member) = members.iter().find(|m| m.path.as_deref() == Some(path)) {
        return Some(member.clone());
    }
    members.iter().find(|m| m.path.as_deref().is_some_and(|p| crate::documents::same_path(p, path))).cloned()
}

/// The `workspace.new` result as the window reads it: the manifest the engine made, and the file
/// it saved it in when `path` was given.
#[derive(Deserialize)]
struct NewReply {
    id: String,
    name: String,
    #[serde(default)]
    path: Option<String>,
}

/// `workspace.new` with a workspace to hold: the engine makes the manifest — a fresh identity, no
/// members — and saves it when `path` is given. Without a path the workspace exists in memory
/// only: the tree shows at once, the workspace is marked unsaved, and the first Save asks for a
/// place (architecture §7). With a path it is opened like any workspace file. A workspace that is
/// already open is refused, so starting a new one never drops an open workspace unasked.
pub(crate) fn new_workspace(app: &mut SolveApp, params: &Value) -> Result<Value, String> {
    if app.scwks.is_some() {
        return Err("close the open workspace before starting a new one".to_string());
    }
    let reply = app.session.execute("workspace.new", params).map_err(|e| e.to_string())?;
    let made: NewReply = serde_json::from_value(reply.clone()).map_err(|e| format!("workspace.new: {e}"))?;
    match made.path {
        Some(path) => {
            OpenWorkspace::open(app, &path, &json!({"path": path}))?;
        }
        None => {
            app.scwks = Some(OpenWorkspace {
                path: None,
                id: made.id,
                name: made.name,
                members: Vec::new(),
                active: None,
                missing: Vec::new(),
                dirty: true,
                closing: false,
                close_pending: false,
                remove_pending: None,
                #[cfg(not(target_arch = "wasm32"))]
                check_rx: Vec::new(),
                check_generation: 0,
                checked: std::collections::HashSet::new(),
            });
            // The workspace is shown: the File / Start page steps aside, as showing a design does.
            app.home.open = false;
        }
    }
    Ok(reply)
}

/// The held workspace as the manifest model: the record's own type, so its rules — fresh member
/// ids, names, limits, the active member — decide every held change, and the first Save serializes
/// exactly what the file-backed commands would have written. Ids and kinds are refused, not
/// guessed, when a held value does not parse.
fn manifest_of(w: &OpenWorkspace) -> Result<Manifest, String> {
    let members = w
        .members
        .iter()
        .map(|m| {
            let id = ids::decode(&m.id).ok_or_else(|| format!("a member id is not a member id: {}", m.id))?;
            let kind = serde_json::from_value::<MemberKind>(json!(m.kind)).map_err(|e| format!("a member kind is not one of the three: {e}"))?;
            Ok(ManifestMember { id, kind, name: m.name.clone(), path: m.path.clone() })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let active = match w.active.as_deref() {
        None => None,
        Some(text) => Some(ids::decode(text).ok_or_else(|| format!("the active member id is not a member id: {text}"))?),
    };
    Ok(Manifest {
        format: FORMAT_V1.to_string(),
        format_pending: Vec::new(),
        id: w.id.clone(),
        name: w.name.clone(),
        members,
        active,
        metadata: Metadata::default(),
    })
}

/// The manifest's members as the tree reads them: ids in base32 as the manifest writes them, kinds
/// as their words, paths as the manifest holds them (whole in memory while unsaved), each with
/// its file's presence.
fn members_of(manifest: &Manifest) -> Vec<Member> {
    manifest
        .members
        .iter()
        .map(|m| {
            let (path, exists) = match &m.path {
                Some(path) => (Some(path.clone()), std::path::Path::new(path).exists()),
                None => (None, false),
            };
            let kind = serde_json::to_value(m.kind).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
            Member { id: ids::encode(m.id), kind, name: m.name.clone(), path, exists }
        })
        .collect()
}

/// Apply `edit` to the held workspace's manifest and hold the result: the record's rules decide
/// (a refusal changes nothing held), and the held tree, active member and missing names follow
/// the manifest. An unsaved workspace is dirty by definition — there is no file to write to.
fn edit_manifest<F>(app: &mut SolveApp, edit: F) -> Result<(), String>
where
    F: FnOnce(&mut Manifest) -> Result<(), String>,
{
    let mut manifest = manifest_of(app.scwks.as_ref().ok_or("no workspace is open")?)?;
    edit(&mut manifest)?;
    manifest.validate().map_err(|e| e.to_string())?;
    let members = members_of(&manifest);
    let active = manifest.active.map(ids::encode);
    if let Some(w) = app.scwks.as_mut() {
        w.members = members;
        w.active = active;
        w.missing = w.members.iter().filter(|m| !m.exists).map(|m| m.name.clone()).collect();
        w.dirty = true;
        // The member set changed: presence checks asked for before this are stale, and every
        // member is asked for again.
        w.bump_check();
    }
    Ok(())
}

/// A held member as a command reports it: the same shape the engine's member replies give.
fn member_json(member: &Member) -> Value {
    json!({"id": member.id, "kind": member.kind, "name": member.name, "path": member.path, "exists": member.exists})
}

/// A parameter's member id as the number the manifest holds, refused like the engine's commands
/// refuse it.
fn member_num(cmd: &str, text: &str) -> Result<u64, String> {
    ids::decode(text).ok_or_else(|| format!("{cmd}: `id` is not a member id: {text:?} (13 characters of base32, as workspace.open gives it)"))
}

/// The `workspace.list` result as the window reads it when it refreshes the members it holds.
#[derive(Deserialize)]
struct ListReply {
    name: String,
    #[serde(default)]
    members: Vec<Member>,
}

/// The parameters for a member operation: the open workspace's own file. A caller-supplied `path`
/// that is not the open workspace's file is refused rather than acting on another workspace, and
/// the open workspace's file is always the one the engine command runs against.
fn member_params(ws: &OpenWorkspace, params: &Value) -> Result<Value, String> {
    let ws_path = ws.path.as_deref().ok_or("the workspace has never been saved")?;
    if let Some(given) = params.get("path").and_then(Value::as_str)
        && !crate::documents::same_path(given, ws_path)
    {
        return Err("that `path` is not the open workspace's file".to_string());
    }
    let mut p = params.clone();
    if let Some(obj) = p.as_object_mut() {
        obj.insert("path".into(), json!(ws_path));
    }
    Ok(p)
}

/// A save's `path`, when given, must name the open workspace's file.
fn check_save_path(ws: &OpenWorkspace, params: &Value) -> Result<(), String> {
    if let Some(given) = params.get("path").and_then(Value::as_str)
        && let Some(ws_path) = ws.path.as_deref()
        && !crate::documents::same_path(given, ws_path)
    {
        return Err("that `path` is not the open workspace's file".to_string());
    }
    Ok(())
}

/// Re-read the manifest with `workspace.list` and replace the members and missing names held, so
/// the tree shows what the file holds after a member operation.
fn refresh_members(app: &mut SolveApp, ws_path: &str) -> Result<(), String> {
    let reply = app.session.execute("workspace.list", &json!({"path": ws_path})).map_err(|e| e.to_string())?;
    let listed: ListReply = serde_json::from_value(reply).map_err(|e| format!("workspace.list: {e}"))?;
    if let Some(w) = app.scwks.as_mut() {
        w.name = listed.name;
        w.members = listed.members;
        w.missing = w.members.iter().filter(|m| !m.exists).map(|m| m.name.clone()).collect();
        // The member set came from the file: presence checks asked for before this are stale.
        w.bump_check();
    }
    Ok(())
}

/// The file a new member design gets: its derived path beside the workspace, refused when a file is
/// already there — asked of the storage in use, so the browser's own files answer like the disk's.
/// Drawings are a different kind of file and are not created here — they are added from an existing
/// file. The browser's authoritative check is the storage's own and is asynchronous, so the browser's
/// new-member flow defers the creation ([`start_member_create`]) instead of writing here; this path
/// stays the synchronous one for hosts that keep the files themselves.
fn new_member_file_path(ws_path: &str, kind: &str, name: &str) -> Result<String, String> {
    let ext = match kind {
        "part_studio" => solidcraft_engine::io::DESIGN_EXT,
        "assembly" => solidcraft_engine::io::ASSEMBLY_EXT,
        _ => return Err("a new drawing member is not created here; give an existing drawing file".to_string()),
    };
    derive_member_path(ws_path, name, ext)
}

/// Create the file a new member design gets: a blank design in a tab of its own, saved to a new
/// file beside the workspace. Returns the new file's path. A path already taken is refused, so
/// creating a member never overwrites a file. Drawings are a different kind of file and are not
/// created here — they are added from an existing file.
fn create_new_member_file(app: &mut SolveApp, ws_path: &str, kind: &str, name: &str) -> Result<String, String> {
    let derived = new_member_file_path(ws_path, kind, name)?;
    // A blank design of its own, shown, then saved to the derived file beside the workspace.
    app.run("file.new", json!({"new_tab": true, "name": name})).map_err(|e| e.to_string())?;
    app.run("file.save", json!({"path": derived})).map_err(|e| e.to_string())?;
    Ok(derived)
}

/// `workspace.add_member` with a workspace open: record a member and open its design. With a `file`
/// the engine records that existing file; without one a new design is created beside the workspace
/// first (the architecture's "new or existing file", §7). The manifest is written at once and the
/// held tree refreshed from it; the design then opens best-effort when it is on disk, and a member
/// whose file cannot be opened stays recorded with the reason in the status. A workspace that has
/// never been saved is recorded in the held manifest instead ([`add_member_unsaved`]).
pub(crate) fn add_member(app: &mut SolveApp, params: &Value) -> Result<Value, String> {
    if app.scwks.as_ref().is_some_and(|w| w.path.is_none()) {
        return add_member_unsaved(app, params);
    }
    let (ws_path, kind, name, file) = {
        let ws = app.scwks.as_ref().ok_or("no workspace is open")?;
        let ws_path = ws.path.clone().ok_or("the workspace has never been saved")?;
        check_save_path(ws, params)?;
        let kind = params.get("kind").and_then(Value::as_str).ok_or("workspace.add_member: missing `kind`")?.to_string();
        let name = params.get("name").and_then(Value::as_str).ok_or("workspace.add_member: missing `name`")?.to_string();
        let file = params.get("file").and_then(Value::as_str).map(str::to_string);
        (ws_path, kind, name, file)
    };
    let file = match file {
        Some(file) => file,
        // The browser's member file is created exclusively and authoritatively, and the answer
        // follows the write: the member is recorded once the file is durable, never over a write in
        // flight or over a file the storage already held. The synchronous create below stays for the
        // hosts that keep the files themselves.
        None if app.services.create_new_file.is_some() => {
            start_member_create(app, ws_path, kind, name, None)?;
            return Ok(json!({"creating": true}));
        }
        None => create_new_member_file(app, &ws_path, &kind, &name)?,
    };
    record_member(app, &ws_path, &kind, &name, &file)
}

/// Record a member whose file exists, the way the synchronous create does: the engine records it in
/// the manifest, the held tree refreshes from it, and the design then opens best-effort — a member
/// whose file cannot be opened stays recorded with the reason in the status. Returns the engine's
/// answer, so the deferred creation can hand it to a control caller once the write is acknowledged.
fn record_member(app: &mut SolveApp, ws_path: &str, kind: &str, name: &str, file: &str) -> Result<Value, String> {
    let reply = app
        .session
        .execute("workspace.add_member", &json!({"path": ws_path, "kind": kind, "name": name, "file": file}))
        .map_err(|e| e.to_string())?;
    refresh_members(app, ws_path)?;
    let exists = reply["member"]["exists"].as_bool().unwrap_or(false);
    let member_id = reply["member"]["id"].as_str().map(str::to_string);
    if exists
        && let Some(id) = &member_id
        && let Err(e) = OpenWorkspace::open_member(app, id)
    {
        app.set_status(e, true);
    }
    Ok(reply)
}

/// The parameters `workspace.add_member` takes while the workspace has never been saved: the
/// engine's contract shape, with `path` accepted and ignored — the held workspace is the target,
/// and it has no file for the member to sit beside yet.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnsavedAddMemberParams {
    kind: String,
    name: String,
    #[serde(default)]
    file: Option<String>,
    /// Accepted because the engine's contract shape carries a `path`, and a caller that follows the
    /// schema names one; the held workspace is the target and has no file for it to name, so it
    /// cannot be honoured and is deliberately not read.
    #[allow(dead_code)]
    #[serde(default)]
    path: Option<String>,
}

/// `workspace.add_member` while the workspace has never been saved: the member is recorded in the
/// held manifest — the record's own rules give it a fresh id and check its name — with its file
/// held whole in memory; its folder-relative form is made at the first Save. A member with no file
/// gets a blank design of its own in a tab; until that design is saved the manifest names a member
/// without one, which opening reports as missing (§8.2's accepted limitation). One naming an
/// existing file opens best-effort, as the file-backed add does.
fn add_member_unsaved(app: &mut SolveApp, params: &Value) -> Result<Value, String> {
    let p: UnsavedAddMemberParams = serde_json::from_value(params.clone()).map_err(|e| format!("workspace.add_member: {e}"))?;
    let kind = serde_json::from_value::<MemberKind>(json!(p.kind))
        .map_err(|_| "workspace.add_member: `kind` must be \"part_studio\", \"assembly\" or \"drawing\"".to_string())?;
    if p.file.is_none() {
        // A blank design of its own, shown in a tab, as the file-backed add creates one beside the workspace.
        app.run("file.new", json!({"new_tab": true, "name": p.name})).map_err(|e| e.to_string())?;
    }
    edit_manifest(app, |manifest| {
        let mut source = ids::IdSource::from_entropy();
        manifest.add_member(&mut source, kind, &p.name, p.file.as_deref()).map_err(|e| e.to_string())?;
        Ok(())
    })?;
    let Some(id) = app.scwks.as_ref().and_then(|w| w.members.last().map(|m| m.id.clone())) else {
        return Err("the member just added is not in the workspace".to_string());
    };
    if p.file.as_deref().is_some_and(solidcraft_engine::io::vfs::exists)
        && let Err(e) = OpenWorkspace::open_member(app, &id)
    {
        app.set_status(e, true);
    }
    let count = app.scwks.as_ref().map_or(0, |w| w.members.len());
    let member = app.scwks.as_ref().and_then(|w| w.members.iter().find(|m| m.id == id)).map_or(Value::Null, member_json);
    Ok(json!({"member": member, "member_count": count}))
}

/// `workspace.remove_member` with a workspace open: the engine drops the member from the manifest
/// and never deletes its file (§4.5), the held tree loses it, and the member's design tab — if one
/// is open — is closed through the ordinary close prompt. Cancelling that prompt leaves the design
/// as a tab the manifest no longer lists; the file is always preserved.
pub(crate) fn remove_member(app: &mut SolveApp, params: &Value) -> Result<Value, String> {
    if app.scwks.as_ref().is_some_and(|w| w.path.is_none()) {
        return remove_member_unsaved(app, params);
    }
    let (ws_path, p, member_path) = {
        let ws = app.scwks.as_ref().ok_or("no workspace is open")?;
        let ws_path = ws.path.clone().ok_or("the workspace has never been saved")?;
        let p = member_params(ws, params)?;
        let id = p.get("id").and_then(Value::as_str).ok_or("workspace.remove_member: missing `id`")?;
        let member_path = ws.members.iter().find(|m| m.id == id).and_then(|m| m.path.clone());
        (ws_path, p, member_path)
    };
    let reply = app.session.execute("workspace.remove_member", &p).map_err(|e| e.to_string())?;
    let removed = reply["removed_id"].as_str().unwrap_or_default().to_string();
    if let Some(w) = app.scwks.as_mut()
        && w.active.as_deref() == Some(removed.as_str())
    {
        w.active = None;
    }
    refresh_members(app, &ws_path)?;
    if let Some(path) = &member_path
        && let Some(i) = crate::documents::tab_of_path(app, path)
    {
        crate::documents::close(app, i, false);
    }
    Ok(reply)
}

/// The parameters `workspace.remove_member` / `workspace.rename_member` /
/// `workspace.reorder_member` / `workspace.set_active` take while the workspace has never been
/// saved: the engine's contract shape, with `path` accepted and ignored — the held workspace is
/// the target — and any other key refused the way the engine's contract refuses it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnsavedMemberParams {
    id: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    before: Option<String>,
    /// Accepted because the engine's contract shape carries a `path`, and a caller that follows the
    /// schema names one; the held workspace is the target and has no file for it to name, so it
    /// cannot be honoured and is deliberately not read.
    #[allow(dead_code)]
    #[serde(default)]
    path: Option<String>,
}

/// `workspace.remove_member` while the workspace has never been saved: the member leaves the held
/// manifest, its design tab — if one is open — closes through the ordinary close prompt, and its
/// file is kept (§4.5: removal never deletes files). Removing the active member clears it, as the
/// engine's command does.
fn remove_member_unsaved(app: &mut SolveApp, params: &Value) -> Result<Value, String> {
    let cmd = "workspace.remove_member";
    let p: UnsavedMemberParams = serde_json::from_value(params.clone()).map_err(|e| format!("{cmd}: {e}"))?;
    let id_text = p.id.clone();
    let id_num = member_num(cmd, &id_text)?;
    let member_path = app.scwks.as_ref().and_then(|w| w.members.iter().find(|m| m.id == id_text)).and_then(|m| m.path.clone());
    edit_manifest(app, |manifest| {
        let index = manifest.members.iter().position(|m| m.id == id_num).ok_or_else(|| format!("the workspace has no member {id_text:?}"))?;
        manifest.members.remove(index);
        if manifest.active == Some(id_num) {
            manifest.active = None;
        }
        Ok(())
    })?;
    if let Some(path) = &member_path
        && let Some(i) = crate::documents::tab_of_path(app, path)
    {
        crate::documents::close(app, i, false);
    }
    let member_count = app.scwks.as_ref().map_or(0, |w| w.members.len());
    Ok(json!({"removed_id": id_text, "member_count": member_count}))
}

/// `workspace.rename_member` with a workspace open: a manifest-only change — the design's own name
/// and its file are untouched (§4.4) — and the held tree is refreshed from the file.
pub(crate) fn rename_member(app: &mut SolveApp, params: &Value) -> Result<Value, String> {
    if app.scwks.as_ref().is_some_and(|w| w.path.is_none()) {
        return rename_member_unsaved(app, params);
    }
    let (ws_path, p) = {
        let ws = app.scwks.as_ref().ok_or("no workspace is open")?;
        (ws.path.clone().ok_or("the workspace has never been saved")?, member_params(ws, params)?)
    };
    let reply = app.session.execute("workspace.rename_member", &p).map_err(|e| e.to_string())?;
    refresh_members(app, &ws_path)?;
    Ok(reply)
}

/// `workspace.rename_member` while the workspace has never been saved: a manifest-only change, as
/// it is once saved (§4.4) — the design's own name and its file are untouched — in the held
/// manifest, under the record's own rules for names.
fn rename_member_unsaved(app: &mut SolveApp, params: &Value) -> Result<Value, String> {
    let cmd = "workspace.rename_member";
    let p: UnsavedMemberParams = serde_json::from_value(params.clone()).map_err(|e| format!("{cmd}: {e}"))?;
    let name = p.name.clone().ok_or_else(|| format!("{cmd}: missing `name`"))?;
    let id_num = member_num(cmd, &p.id)?;
    edit_manifest(app, |manifest| {
        let index = manifest.members.iter().position(|m| m.id == id_num).ok_or_else(|| format!("the workspace has no member {:?}", p.id))?;
        manifest.members[index].name = name;
        Ok(())
    })?;
    let member = app.scwks.as_ref().and_then(|w| w.members.iter().find(|m| m.id == p.id)).map_or(Value::Null, member_json);
    let member_count = app.scwks.as_ref().map_or(0, |w| w.members.len());
    Ok(json!({"member": member, "member_count": member_count}))
}

/// `workspace.reorder_member` with a workspace open: the engine moves the member and writes the
/// manifest, and the held tree takes the new order from the file.
pub(crate) fn reorder_member(app: &mut SolveApp, params: &Value) -> Result<Value, String> {
    if app.scwks.as_ref().is_some_and(|w| w.path.is_none()) {
        return reorder_member_unsaved(app, params);
    }
    let (ws_path, p) = {
        let ws = app.scwks.as_ref().ok_or("no workspace is open")?;
        (ws.path.clone().ok_or("the workspace has never been saved")?, member_params(ws, params)?)
    };
    let reply = app.session.execute("workspace.reorder_member", &p).map_err(|e| e.to_string())?;
    refresh_members(app, &ws_path)?;
    Ok(reply)
}

/// `workspace.reorder_member` while the workspace has never been saved: the member moves in the
/// held manifest's display order, by the same rule the engine's command follows — before the
/// member `before` names, or to the end when it is left out.
fn reorder_member_unsaved(app: &mut SolveApp, params: &Value) -> Result<Value, String> {
    let cmd = "workspace.reorder_member";
    let p: UnsavedMemberParams = serde_json::from_value(params.clone()).map_err(|e| format!("{cmd}: {e}"))?;
    let id_num = member_num(cmd, &p.id)?;
    let before = match p.before.as_deref() {
        Some(text) => Some((text.to_string(), member_num(cmd, text)?)),
        None => None,
    };
    edit_manifest(app, |manifest| {
        let from = manifest.members.iter().position(|m| m.id == id_num).ok_or_else(|| format!("the workspace has no member {:?}", p.id))?;
        let member = manifest.members.remove(from);
        let to = match &before {
            Some((text, before_id)) => {
                if *before_id == id_num {
                    return Err("`before` names the member being moved".to_string());
                }
                manifest.members.iter().position(|m| m.id == *before_id).ok_or_else(|| format!("the workspace has no member {text:?}"))?
            }
            None => manifest.members.len(),
        };
        manifest.members.insert(to, member);
        Ok(())
    })?;
    let members: Vec<Value> = app.scwks.as_ref().map_or_else(Vec::new, |w| w.members.iter().map(member_json).collect());
    Ok(json!({"members": members}))
}

/// `workspace.set_active` with a workspace open: the engine marks the member shown last and writes
/// the manifest, and the held active member follows.
pub(crate) fn set_active_member(app: &mut SolveApp, params: &Value) -> Result<Value, String> {
    if app.scwks.as_ref().is_some_and(|w| w.path.is_none()) {
        return set_active_member_unsaved(app, params);
    }
    let p = {
        let ws = app.scwks.as_ref().ok_or("no workspace is open")?;
        member_params(ws, params)?
    };
    let reply = app.session.execute("workspace.set_active", &p).map_err(|e| e.to_string())?;
    let active = reply["active"].as_str().map(str::to_string);
    if let Some(w) = app.scwks.as_mut() {
        w.active = active;
    }
    Ok(reply)
}

/// `workspace.set_active` while the workspace has never been saved: the held active member is the
/// one named, under the record's rule that the active member is one of the workspace's.
fn set_active_member_unsaved(app: &mut SolveApp, params: &Value) -> Result<Value, String> {
    let cmd = "workspace.set_active";
    let p: UnsavedMemberParams = serde_json::from_value(params.clone()).map_err(|e| format!("{cmd}: {e}"))?;
    let id_num = member_num(cmd, &p.id)?;
    edit_manifest(app, |manifest| {
        if manifest.member(id_num).is_none() {
            return Err(format!("the workspace has no member {:?}", p.id));
        }
        manifest.active = Some(id_num);
        Ok(())
    })?;
    Ok(json!({"active": p.id}))
}

/// The member row's menu ([`crate::context_menu::Target::WorkspaceMember`]): what the tree asks of
/// one member — opened, made the active one, renamed, moved within its kind's group, and removed
/// from the workspace. Every action runs the lifecycle functions above (and the engine's commands
/// behind them); the menu adds no rule of its own.
pub(crate) fn member_items(app: &SolveApp, id: &str) -> Vec<ui_kit::Item> {
    let Some(w) = app.scwks.as_ref() else { return Vec::new() };
    let Some(index) = w.members.iter().position(|m| m.id == id) else { return Vec::new() };
    let kind = &w.members[index].kind;
    // Moving keeps a member within its kind's group, in the manifest's order: up when a member of
    // the kind precedes it, down when one follows. At either edge the item is off, as the move
    // would change nothing.
    let up = w.members[..index].iter().rev().any(|m| m.kind == *kind);
    let down = w.members[index + 1..].iter().any(|m| m.kind == *kind);
    let p = json!({"id": id});
    vec![
        crate::context_menu::act("ui.workspaceMemberOpen", "Open", "open").with(p.clone()),
        crate::context_menu::act("ui.workspaceMemberSetActive", "Set Active", "").with(p.clone()).on(w.active.as_deref() != Some(id)),
        crate::context_menu::act("ui.workspaceMemberRename", "Rename", "edit").with(p.clone()),
        ui_kit::Item::sep(),
        crate::context_menu::act("ui.workspaceMemberMoveUp", "Move up", "").with(p.clone()).on(up),
        crate::context_menu::act("ui.workspaceMemberMoveDown", "Move down", "").with(p.clone()).on(down),
        ui_kit::Item::sep(),
        crate::context_menu::act("ui.workspaceMemberRemove", "Remove", "delete").with(p),
    ]
}

/// The add-member menu ([`crate::context_menu::Target::WorkspaceAdd`]) from the panel header's
/// button: a new design of either kind, or an existing design file. A drawing joins as an existing
/// file only — a new drawing member is not created here ([`create_new_member_file`]).
pub(crate) fn add_member_items(_app: &SolveApp) -> Vec<ui_kit::Item> {
    vec![
        crate::context_menu::act("ui.workspaceNewPartStudio", "New Part Studio", "plus").with(json!({"kind": "part_studio"})),
        crate::context_menu::act("ui.workspaceNewAssembly", "New Assembly", "plus").with(json!({"kind": "assembly"})),
        ui_kit::Item::sep(),
        crate::context_menu::act("ui.workspaceAddExisting", "Add Existing Design…", "folder"),
    ]
}

/// "New Part Studio" / "New Assembly" from the add menu: a member named after its kind, numbered
/// after the ones of its kind already held, added through the same [`add_member`] the command runs
/// — a new design file beside the workspace once saved, a held blank design while not.
pub(crate) fn add_member_default(app: &mut SolveApp, kind: &str) {
    let count = app.scwks.as_ref().map_or(0, |w| w.members.iter().filter(|m| m.kind == kind).count()) + 1;
    let name = match kind {
        "part_studio" => format!("Part Studio {count}"),
        "assembly" => format!("Assembly {count}"),
        _ => return,
    };
    if let Err(e) = add_member(app, &json!({"kind": kind, "name": name})) {
        app.set_status(e, true);
    }
}

/// "Add Existing Design…" from the add menu: the Open picker chooses a design file, and the member
/// is recorded for it through the same [`add_member`] the command runs — named after the file's
/// stem, of the kind its extension says. Cancelling the picker adds nothing, as it does a Save.
pub(crate) fn add_existing_member(app: &mut SolveApp) {
    let exts: Vec<&str> = solidcraft_engine::io::DESIGN_EXTS.iter().copied().chain([solidcraft_engine::io::DRAWING_EXT]).collect();
    app.pick_open_for(&exts, |app, chosen| {
        let Some(path) = chosen else { return };
        let Some(kind) = kind_for_file(&path) else {
            app.set_status(format!("{path} is not a design this workspace can hold"), true);
            return;
        };
        let name = std::path::Path::new(&path).file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
        if let Err(e) = add_member(app, &json!({"kind": kind, "name": name, "file": path})) {
            app.set_status(e, true);
        }
    });
}

/// The member kind a design file's extension says: a drawing, an assembly, or a part studio.
fn kind_for_file(path: &str) -> Option<&'static str> {
    let ext = std::path::Path::new(path).extension()?.to_string_lossy().to_lowercase();
    if ext == solidcraft_engine::io::DRAWING_EXT {
        Some("drawing")
    } else if ext == solidcraft_engine::io::ASSEMBLY_EXT {
        Some("assembly")
    } else if solidcraft_engine::io::DESIGN_EXTS.iter().any(|known| *known == ext) {
        Some("part_studio")
    } else {
        None
    }
}

/// Move up / Move down from the member's menu: the member moves within its kind's group, by the
/// same [`reorder_member`] the command runs — before the previous member of the kind (up), before
/// the member that follows the next one, or to the end when it is the last (down). The active
/// member is untouched, and at either edge of the group nothing changes.
pub(crate) fn move_member(app: &mut SolveApp, id: &str, up: bool) {
    // `Some(Some(before))`: move before that member. `Some(None)`: move to the end. `None`: the
    // member is not held, or its kind's group has no member in that direction.
    let plan = app.scwks.as_ref().and_then(|w| {
        let index = w.members.iter().position(|m| m.id == id)?;
        let kind = &w.members[index].kind;
        if up {
            let prev = w.members[..index].iter().rev().find(|m| m.kind == *kind)?;
            Some(Some(prev.id.clone()))
        } else {
            let next = w.members[index + 1..].iter().find(|m| m.kind == *kind)?;
            // `Some(None)`: the next member of the kind is the last, so this one moves to the end.
            Some(w.members.iter().position(|m| m.id == next.id).and_then(|pos| w.members.get(pos + 1).map(|m| m.id.clone())))
        }
    });
    match plan {
        Some(Some(before)) => {
            if let Err(e) = reorder_member(app, &json!({"id": id, "before": before})) {
                app.set_status(e, true);
            }
        }
        Some(None) => {
            if let Err(e) = reorder_member(app, &json!({"id": id})) {
                app.set_status(e, true);
            }
        }
        None => app.set_status("that member cannot move further in its group".to_string(), true),
    }
}

/// The tree's Remove on a member: the question stands ([`OpenWorkspace::remove_pending`]) and the
/// member leaves the workspace only from the answer ([`remove_member_prompt`]), never before. Its
/// design file is not deleted (§4.5); a dirty member design takes the ordinary close prompts after.
pub(crate) fn request_remove_member(app: &mut SolveApp, id: &str) {
    let known = app.scwks.as_ref().is_some_and(|w| w.members.iter().any(|m| m.id == id));
    if !known {
        app.set_status("that member is not in the open workspace".to_string(), true);
        return;
    }
    if let Some(w) = app.scwks.as_mut() {
        w.remove_pending = Some(id.to_string());
    }
}

/// The file a new member design gets beside the workspace: the workspace's own name, the member's
/// name made safe for a file name, and the kind's extension. A path already taken is refused, so
/// creating a member never overwrites a file — asked of the storage in use, so the browser's own
/// files answer like the disk's.
fn derive_member_path(ws_path: &str, name: &str, ext: &str) -> Result<String, String> {
    if cfg!(target_arch = "wasm32") && is_browser_disk_workspace(ws_path) {
        return Err(disk_workspace_member_refusal());
    }
    let dir = std::path::Path::new(ws_path).parent().ok_or("the workspace file has no folder")?;
    let stem = std::path::Path::new(ws_path).file_stem().and_then(|s| s.to_str()).ok_or("the workspace file has no name")?;
    let safe = sanitize_name(name);
    if safe.is_empty() {
        return Err("the member name has no characters a file name can hold".to_string());
    }
    let path = dir.join(format!("{stem}-{safe}.{ext}"));
    let shown = path.to_string_lossy().into_owned();
    if solidcraft_engine::io::vfs::exists(&shown) {
        return Err(format!("a file is already there: {shown}"));
    }
    Ok(shown)
}

/// Whether `ws_path` is a workspace the browser keeps on the computer's disk: `/disk/<id>/<name>`,
/// the engine path of one file handle. The web app names these prefixes (its `disk.rs`), and
/// `home.rs` shows paths with them the same way.
fn is_browser_disk_workspace(ws_path: &str) -> bool {
    ws_path.starts_with("/disk/")
}

/// The refusal for a new member beside a workspace the browser keeps on the computer's disk: one
/// handle keeps one file, so the member's derived path would be written through the workspace's
/// own handle and replace it. Refused before anything is written: the workspace moves to the
/// browser's storage (Save As), or its members are added from existing files.
fn disk_workspace_member_refusal() -> String {
    "a workspace saved on your computer's disk cannot take new members in the browser: each disk file is kept as one file, and a new member would write over the workspace file itself. Save the workspace in browser storage (Save As), or add members from existing files".to_string()
}

/// A member name made safe for a file name: the characters a file name cannot hold are removed.
fn sanitize_name(name: &str) -> String {
    name.chars().filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') && !c.is_control()).collect()
}

/// Save the open member designs through the existing save-all (§4.6), and refuse the workspace save
/// when a member design could not be saved: the manifest must not point at designs holding work
/// that is not in their files.
fn save_member_designs(app: &mut SolveApp) -> Result<(), String> {
    if app.services.persist_design.is_some() {
        return save_member_designs_browser(app);
    }
    let saved = crate::save_job::run_save_all(app, &json!({}))?;
    let member_paths: Vec<String> = match app.scwks.as_ref() {
        Some(w) => w.members.iter().filter_map(|m| m.path.clone()).collect(),
        None => Vec::new(),
    };
    let mut member_docs = Vec::new();
    for p in &member_paths {
        if let Some(s) = crate::documents::session_at(app, p) {
            member_docs.push(s.document_id.clone());
        }
    }
    if let Some(skipped) = saved["skipped"].as_array() {
        for entry in skipped {
            let doc_id = entry["document_id"].as_str().unwrap_or_default();
            if member_docs.iter().any(|d| d == doc_id) {
                let name = entry["name"].as_str().unwrap_or("a member");
                let reason = entry["reason"].as_str().unwrap_or("it could not be saved");
                return Err(format!("member `{name}` was not saved ({reason}); the workspace is not saved"));
            }
        }
    }
    Ok(())
}

/// The browser's save-all runs asynchronously with host storage and cannot complete inside this
/// synchronous command, so member designs are saved the way the browser's synchronous save-all
/// fallback does: each dirty member's scratch copy writes through the engine — its bytes reach
/// browser storage through the next flush — and the session takes the saved state. A member that
/// cannot be saved refuses the workspace save exactly as the native path does, with the same
/// reasons. Designs that are not members keep their own save flow.
fn save_member_designs_browser(app: &mut SolveApp) -> Result<(), String> {
    if app.docs.save_prompt_busy() {
        return Err("finish the save prompt before saving the workspace".to_string());
    }
    let member_paths: Vec<String> = match app.scwks.as_ref() {
        Some(w) => w.members.iter().filter_map(|m| m.path.clone()).collect(),
        None => return Ok(()),
    };
    let refreshing_assembly = app.edit_in_place.refreshing_assembly_path().map(str::to_owned);
    let params = crate::toolbar::provenance_params(app);
    let keep_print_faces = app.preferences.keep_print_faces;
    for path in &member_paths {
        let Some(session) = crate::documents::session_at(app, path) else { continue };
        if !session.is_dirty() || session.unchanged_import() {
            continue;
        }
        let (uid, document_id, name, previous_path) = (session.uid, session.document_id.clone(), session.doc.name.clone(), session.path.clone());
        let busy = crate::save_job::host_pending(app, uid) || crate::save_job::host_path_pending(app, path);
        let refusing = solidcraft_engine::save_all_skip_reason(session)
            .or(refreshing_assembly
                .as_deref()
                .is_some_and(|asm| session.path.as_deref().is_some_and(|p| crate::documents::same_path(p, asm)))
                .then_some("refreshing"))
            .or(busy.then_some("busy"));
        if let Some(reason) = refusing {
            return Err(format!("member `{name}` was not saved ({reason}); the workspace is not saved"));
        }
        let mut copy = session.scratch();
        copy.path.clone_from(&session.path);
        copy.signing_allowed = true;
        copy.keep_print_faces = keep_print_faces;
        match copy.execute("file.save", &params) {
            Ok(_) => {
                if let Some((_, owner)) = crate::documents::session_by_uid_mut(app, uid, &document_id) {
                    owner.adopt_save(&copy);
                }
                crate::save_job::adopt_saved_metadata(app, uid, &document_id, previous_path);
            }
            Err(e) => return Err(format!("member `{name}` was not saved ({e}); the workspace is not saved")),
        }
    }
    Ok(())
}

/// Write the shown member as the workspace's active member (§4.3: the member shown last is the one
/// saved as active). When the shown design is not a member, the active member is left as it was.
fn sync_active_member(app: &mut SolveApp) -> Result<(), String> {
    let Some(shown_path) = app.session.path.clone() else { return Ok(()) };
    let found = app.scwks.as_ref().and_then(|w| {
        w.members
            .iter()
            .find(|m| m.path.as_deref().is_some_and(|p| crate::documents::same_path(p, &shown_path)))
            .map(|m| (m.id.clone(), w.path.clone()))
    });
    let Some((member_id, ws_path)) = found else { return Ok(()) };
    app.session.execute("workspace.set_active", &json!({"path": ws_path, "id": member_id})).map_err(|e| e.to_string())?;
    if let Some(w) = app.scwks.as_mut() {
        w.active = Some(member_id);
    }
    Ok(())
}

/// `workspace.save` with a workspace open: the member designs are saved first through the existing
/// save-all (§4.6), a member that could not be saved refuses the whole save, the shown member is
/// written as the active one (§4.3), and only then is the manifest written. A failure leaves the
/// manifest unwritten and the workspace as it was. A workspace that has never been saved takes the
/// first-Save flow instead ([`save_workspace_unsaved`]).
pub(crate) fn save_workspace(app: &mut SolveApp, params: &Value) -> Result<Value, String> {
    if app.scwks.as_ref().is_some_and(|w| w.path.is_none()) {
        return save_workspace_unsaved(app, params);
    }
    let ws_path = {
        let ws = app.scwks.as_ref().ok_or("no workspace is open")?;
        check_save_path(ws, params)?;
        ws.path.clone().ok_or("the workspace has never been saved; use workspace.save_as")?
    };
    // The browser writes through host storage and answers once it is durable: the save begins here and
    // [`tick_workspace_saving`] completes it, so success is never reported over a write in flight.
    if app.services.persist_design.is_some() {
        start_workspace_save(app, WorkspaceSaveKind::Save, ws_path, None, false)?;
        return Ok(json!({"saving": true}));
    }
    save_member_designs(app)?;
    sync_active_member(app)?;
    app.session.execute("workspace.save", &json!({"path": ws_path})).map_err(|e| e.to_string())?;
    if let Some(w) = app.scwks.as_mut() {
        w.dirty = false;
        // The save wrote member files: presence checks asked for before this are stale.
        w.bump_check();
    }
    // A saved workspace is recent, the way a saved design is.
    app.home.add_recent(&ws_path);
    Ok(json!({"saved": true, "path": ws_path}))
}

/// The parameters `workspace.save` takes while the workspace has never been saved: `path` names
/// the destination, or is left out and the Save As picker asks for a place.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnsavedSaveParams {
    #[serde(default)]
    path: Option<String>,
}

/// `workspace.save` while the workspace has never been saved — the first Save. A `path` names the
/// destination and the write runs now; without one the Save As picker asks for a place, the way an
/// unsaved design asks, and the write runs when it answers. Cancelling the picker, or a write that
/// fails, leaves the workspace unsaved and open with its members and tabs as they were.
fn save_workspace_unsaved(app: &mut SolveApp, params: &Value) -> Result<Value, String> {
    let p: UnsavedSaveParams = serde_json::from_value(params.clone()).map_err(|e| format!("workspace.save: {e}"))?;
    match p.path {
        Some(dest) => {
            // The browser writes through host storage and answers once it is durable; the first Save
            // begins here and [`tick_workspace_saving`] completes it.
            if app.services.persist_design.is_some() {
                start_workspace_save(app, WorkspaceSaveKind::First, dest, None, false)?;
                return Ok(json!({"saving": true}));
            }
            first_save(app, &dest)?;
            Ok(json!({"saved": true, "path": dest}))
        }
        None => {
            let default = first_save_default_name(app);
            app.pick_save(&default, &[solidcraft_engine::io::WORKSPACE_EXT], |app, chosen| {
                let Some(path) = chosen else { return };
                // The browser's first Save goes through host storage and is answered when durable; the
                // native one writes synchronously, as it always has. Cancelling the picker (no `chosen`)
                // leaves the workspace unsaved and open, as it does a design.
                let result = if app.services.persist_design.is_some() {
                    start_workspace_save(app, WorkspaceSaveKind::First, path, None, false)
                } else {
                    first_save(app, &path)
                };
                if let Err(e) = result {
                    app.set_status(e, true);
                }
            });
            Ok(json!({"saving": true}))
        }
    }
}

/// The Save As picker's default file name for the first Save: the workspace's own name made safe
/// for a file name, with the workspace extension — the name the workspace is shown under.
fn first_save_default_name(app: &SolveApp) -> String {
    let stem = app.scwks.as_ref().map_or_else(String::new, |w| sanitize_name(&w.name));
    let name = if stem.is_empty() { "workspace".to_string() } else { stem };
    format!("{name}.{}", solidcraft_engine::io::WORKSPACE_EXT)
}

/// The first Save of a workspace that has never been saved: the member designs are saved first
/// (§4.6, a member that could not be saved refuses the whole save), the manifest is made whole
/// against the chosen folder — each member's path by the one rule every link follows — validated
/// by the record's own rules, and written atomically to `dest`. The held workspace takes the new
/// backing path only after the write succeeded, and its members are then refreshed from the file
/// like any workspace's. A file already at `dest` is refused, not replaced: the first Save makes a
/// new workspace file; moving onto one that exists is Save As's business.
fn first_save(app: &mut SolveApp, dest: &str) -> Result<(), String> {
    if dest.trim().is_empty() || dest.len() >= 4096 {
        return Err("`path` must be a whole path, not blank and under 4096 bytes".to_string());
    }
    if solidcraft_engine::io::vfs::exists(dest) {
        return Err(format!("a file is already there: {dest}"));
    }
    save_member_designs(app)?;
    let manifest = {
        let w = app.scwks.as_ref().ok_or("no workspace is open")?;
        let mut manifest = manifest_of(w)?;
        for member in &mut manifest.members {
            if let Some(path) = &member.path {
                member.path = Some(solidcraft_engine::cmd::stored(Some(dest), std::path::Path::new(path)));
            }
        }
        manifest.validate().map_err(|e| e.to_string())?;
        manifest
    };
    solidcraft_engine::io::save_workspace_file(dest, &manifest).map_err(|e| format!("{dest}: {e}"))?;
    if let Some(w) = app.scwks.as_mut() {
        w.path = Some(dest.to_string());
        w.dirty = false;
    }
    refresh_members(app, dest)?;
    // The workspace now has its file: it is recent, the way a saved design is.
    app.home.add_recent(dest);
    Ok(())
}

/// `workspace.save_as` with a workspace open: the member designs are saved first, the shown member
/// is written as active, and the engine writes the manifest to `new_path`, rebasing each member's
/// stored path so it still names the same file (§4.5). The held workspace follows the new file;
/// member files do not move, so open tabs keep resolving. A failure leaves the old file in place.
pub(crate) fn save_workspace_as(app: &mut SolveApp, params: &Value) -> Result<Value, String> {
    if app.scwks.as_ref().is_some_and(|w| w.path.is_none()) {
        // Save As before the first Save asks for the place the workspace has never had: the same
        // first-Save write, to the path named.
        let new_path = params.get("new_path").and_then(Value::as_str).ok_or("workspace.save_as: missing `new_path`")?.to_string();
        // The browser writes through host storage and answers once it is durable, the same first-Save
        // write the native path runs synchronously.
        if app.services.persist_design.is_some() {
            start_workspace_save(app, WorkspaceSaveKind::First, new_path, None, false)?;
            return Ok(json!({"saving": true}));
        }
        first_save(app, &new_path)?;
        let w = app.scwks.as_ref().ok_or("no workspace is open")?;
        return Ok(json!({"id": w.id, "name": w.name, "path": new_path, "member_count": w.members.len()}));
    }
    let (ws_path, new_path) = {
        let ws = app.scwks.as_ref().ok_or("no workspace is open")?;
        check_save_path(ws, params)?;
        let ws_path = ws.path.clone().ok_or("the workspace has never been saved")?;
        let new_path = params.get("new_path").and_then(Value::as_str).ok_or("workspace.save_as: missing `new_path`")?.to_string();
        if crate::documents::same_path(&ws_path, &new_path) {
            return Err("the new path is the workspace's own file".to_string());
        }
        (ws_path, new_path)
    };
    // The browser writes through host storage and answers once it is durable: Save As begins here and
    // [`tick_workspace_saving`] completes it, rebasing every member path to the new file's folder.
    if app.services.persist_design.is_some() {
        start_workspace_save(app, WorkspaceSaveKind::SaveAs, new_path, None, false)?;
        return Ok(json!({"saving": true}));
    }
    save_member_designs(app)?;
    sync_active_member(app)?;
    let reply = app.session.execute("workspace.save_as", &json!({"path": ws_path, "new_path": new_path})).map_err(|e| e.to_string())?;
    if let Some(w) = app.scwks.as_mut() {
        w.path = Some(new_path.clone());
        w.dirty = false;
    }
    refresh_members(app, &new_path)?;
    // The workspace's new file is recent, the way a design saved under a new name is.
    app.home.add_recent(&new_path);
    Ok(reply)
}

/// What a browser workspace save was asked to do. The kind decides where the manifest is written,
/// whether the held workspace takes a new backing path, and the shape of the reply.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum WorkspaceSaveKind {
    /// `workspace.save` to the workspace's own existing file: the held path stays and the shown
    /// member becomes active.
    Save,
    /// `workspace.save_as` to a new file: the held workspace follows it and the shown member becomes
    /// active.
    SaveAs,
    /// The first Save of a workspace that has never been saved: the held workspace takes `dest` and
    /// the active member is left as it was.
    First,
}

/// One member design's write in flight: the scratch copy prepared for a host save, and the browser's
/// acknowledgment of it. The member is adopted as saved only when that acknowledgment says the write
/// landed, so a member whose file is not durable is never left clean.
struct MemberWrite {
    uid: u64,
    document_id: String,
    previous_path: Option<String>,
    name: String,
    original_name: String,
    copy: Session,
    done: Receiver<Result<(), String>>,
}

/// A browser workspace save under way. Phase one writes every dirty member design through host
/// storage, each acknowledged; phase two writes the manifest, but only once every member write is
/// acknowledged, so a workspace is never reported saved over a member whose work is not durable. The
/// workspace stays dirty until the manifest's own write is acknowledged. It is held on [`SolveApp`]
/// until the answers arrive and is taken up by [`crate::save_job::tick`], the same lifecycle a
/// design's host save runs on.
pub(crate) struct WorkspaceSaving {
    kind: WorkspaceSaveKind,
    /// Where the manifest is written: the workspace's own file, a new file, or the first Save's
    /// destination.
    dest: String,
    /// The active member to record once the save is durable.
    active: Option<String>,
    /// Member design writes in flight.
    members: Vec<MemberWrite>,
    /// The manifest write, started once every member write is acknowledged.
    manifest: Option<Receiver<Result<(), String>>>,
    /// The control reply, answered once the save is durable or has failed.
    reply: Option<Sender<Value>>,
    /// The workspace's member tabs close once the save is durable: the close prompt's Save answer
    /// waits for the same durability as everything else, so a workspace never closes over a write
    /// still in flight ([`answer_workspace_close`]).
    close_after: bool,
    /// The first member write that failed, kept across ticks. A member can fail while a sibling's
    /// write is still in flight; the save must stay refused even once that sibling lands, so the
    /// failure outlives the tick that saw it instead of dying with a local.
    failure: Option<String>,
}

/// Start a browser workspace save: every dirty member design is prepared for an acknowledged write
/// and the member writes begin at once. The manifest is held back until those writes are
/// acknowledged ([`tick_workspace_saving`]). Refusals a synchronous save makes before writing anything
/// — a busy member, a member that cannot be saved, a first Save onto a file that already exists — are
/// made here, so they answer immediately and nothing is written. `reply`, when given, is answered by
/// [`tick_workspace_saving`] once the save is durable or has failed, the way a design's host save
/// answers its control caller. `close_after` closes the workspace's member tabs once the save is
/// durable, for the close prompt's Save answer.
pub(crate) fn start_workspace_save(
    app: &mut SolveApp,
    kind: WorkspaceSaveKind,
    dest: String,
    reply: Option<Sender<Value>>,
    close_after: bool,
) -> Result<(), String> {
    if app.file_picker_busy() || app.docs.save_prompt_busy() || app.workspace_saving.is_some() {
        return Err("a file operation is in progress".into());
    }
    if app.scwks.is_none() {
        return Err("no workspace is open".into());
    }
    if dest.trim().is_empty() || dest.len() >= 4096 {
        return Err("`path` must be a whole path, not blank and under 4096 bytes".into());
    }
    // The first Save makes a new workspace file; moving onto one that exists is Save As's business.
    if kind == WorkspaceSaveKind::First && solidcraft_engine::io::vfs::exists(&dest) {
        return Err(format!("a file is already there: {dest}"));
    }
    let members = prepare_member_writes(app)?;
    let active = active_member_for_save(app, &kind);
    app.workspace_saving = Some(WorkspaceSaving { kind, dest, active, members, manifest: None, reply, close_after, failure: None });
    Ok(())
}

/// Prepare every dirty member design for an acknowledged write, refusing the save the way the
/// synchronous browser path does when a member is busy, cannot be saved, or is refreshing an assembly.
/// Each member's bytes come from a scratch copy prepared for a host save, so nothing reaches the
/// engine's file queue: every write goes to host storage on its own, acknowledged.
fn prepare_member_writes(app: &mut SolveApp) -> Result<Vec<MemberWrite>, String> {
    if app.docs.save_prompt_busy() {
        return Err("finish the save prompt before saving the workspace".into());
    }
    let member_paths: Vec<String> = match app.scwks.as_ref() {
        Some(w) => w.members.iter().filter_map(|m| m.path.clone()).collect(),
        None => return Ok(Vec::new()),
    };
    let refreshing_assembly = app.edit_in_place.refreshing_assembly_path().map(str::to_owned);
    let params = crate::toolbar::provenance_params(app);
    let keep_print_faces = app.preferences.keep_print_faces;
    let persist = app.services.persist_design.as_ref().ok_or("no host design storage")?;
    let mut writes = Vec::new();
    for path in &member_paths {
        let Some(session) = crate::documents::session_at(app, path) else { continue };
        if !session.is_dirty() || session.unchanged_import() {
            continue;
        }
        let (uid, document_id, name, previous_path, original_name) =
            (session.uid, session.document_id.clone(), session.doc.name.clone(), session.path.clone(), session.doc.name.clone());
        let busy = crate::save_job::host_pending(app, uid) || crate::save_job::host_path_pending(app, path);
        let refusing = solidcraft_engine::save_all_skip_reason(session)
            .or(refreshing_assembly
                .as_deref()
                .is_some_and(|asm| session.path.as_deref().is_some_and(|p| crate::documents::same_path(p, asm)))
                .then_some("refreshing"))
            .or(busy.then_some("busy"));
        if let Some(reason) = refusing {
            return Err(format!("member `{name}` was not saved ({reason}); the workspace is not saved"));
        }
        let mut copy = session.scratch();
        copy.path.clone_from(&session.path);
        copy.signing_allowed = true;
        copy.keep_print_faces = keep_print_faces;
        let (_, bytes) =
            copy.prepare_host_save("file.save", &params).map_err(|e| format!("member `{name}` was not saved ({e}); the workspace is not saved"))?;
        let copy_path = copy.path.clone().ok_or_else(|| format!("member `{name}` has no file to save"))?;
        let done = persist(copy_path, bytes);
        writes.push(MemberWrite { uid, document_id, previous_path, name, original_name, copy, done });
    }
    Ok(writes)
}

/// The active member a save records: the shown design when it is a member, else the held active one.
/// The first Save leaves the active member as it was, the way the synchronous first-Save flow does.
fn active_member_for_save(app: &SolveApp, kind: &WorkspaceSaveKind) -> Option<String> {
    let w = app.scwks.as_ref()?;
    match kind {
        WorkspaceSaveKind::First => w.active.clone(),
        WorkspaceSaveKind::Save | WorkspaceSaveKind::SaveAs => {
            let shown = app.session.path.as_deref()?;
            w.members
                .iter()
                .find(|m| m.path.as_deref().is_some_and(|p| crate::documents::same_path(p, shown)))
                .map(|m| m.id.clone())
                .or_else(|| w.active.clone())
        }
    }
}

/// Take up a browser workspace save: acknowledge each member design's write as the browser answers
/// it and adopt the ones that landed, then — only once every member write is acknowledged — write the
/// manifest. The workspace is clean only once the manifest's own write is acknowledged; a failed
/// member or manifest write leaves it dirty and open exactly as it was, its members retryable, and
/// answers the control reply with the error.
pub(crate) fn tick_workspace_saving(app: &mut SolveApp) {
    let Some(mut saving) = app.workspace_saving.take() else { return };
    let mut pending = false;
    let mut i = 0;
    while i < saving.members.len() {
        let result = match saving.members[i].done.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => {
                pending = true;
                i += 1;
                continue;
            }
            Err(TryRecvError::Disconnected) => Err("the write to browser storage stopped".to_string()),
        };
        let member = saving.members.remove(i);
        match result {
            Ok(()) => adopt_member_on_ack(app, member),
            Err(e) => {
                saving.failure.get_or_insert_with(|| format!("member `{}` was not saved ({e}); the workspace is not saved", member.name));
            }
        }
    }
    if pending {
        // A sibling write is still in flight. The failure recorded above lives in `saving`, so it
        // survives this early return and the save stays refused once the last sibling's write lands.
        app.workspace_saving = Some(saving);
        return;
    }
    // A member write failed: the manifest is not written, so the workspace is not saved. Its member
    // stays dirty and retryable; the ones that landed are already durable.
    let failure = saving.failure.take();
    if let Some(err) = failure {
        finish_workspace_save(app, saving, Err(err));
        return;
    }
    // Every member design is durable, or there was nothing to write: the manifest may go now.
    if saving.manifest.is_none() {
        match start_manifest_write(app, &saving.dest, saving.active.as_ref()) {
            Ok(done) => saving.manifest = Some(done),
            Err(e) => {
                finish_workspace_save(app, saving, Err(e));
                return;
            }
        }
    }
    let Some(manifest_done) = saving.manifest.take() else {
        app.workspace_saving = Some(saving);
        return;
    };
    match manifest_done.try_recv() {
        Ok(Ok(())) => finish_workspace_save(app, saving, Ok(())),
        Ok(Err(e)) => finish_workspace_save(app, saving, Err(format!("the workspace file was not saved ({e}); the workspace is not saved"))),
        Err(TryRecvError::Empty) => {
            saving.manifest = Some(manifest_done);
            app.workspace_saving = Some(saving);
        }
        Err(TryRecvError::Disconnected) => finish_workspace_save(app, saving, Err("the write to browser storage stopped".into())),
    }
}

/// Adopt a member design whose write the browser acknowledged: the member takes its saved state, so
/// its work is now durable and its tab is clean, and its save is recorded the way a design's own save
/// is. A member the user edited while its write was in flight keeps those edits unsaved.
fn adopt_member_on_ack(app: &mut SolveApp, member: MemberWrite) {
    let MemberWrite { uid, document_id, previous_path, original_name, copy, .. } = member;
    if let Some((_, owner)) = crate::documents::session_by_uid_mut(app, uid, &document_id) {
        owner.adopt_host_save(&copy, &original_name);
    }
    crate::save_job::adopt_saved_metadata(app, uid, &document_id, previous_path);
}

/// Start the manifest write: the bytes are built from the held workspace and handed to host storage,
/// which acknowledges them like any other write.
fn start_manifest_write(app: &SolveApp, dest: &str, active: Option<&String>) -> Result<Receiver<Result<(), String>>, String> {
    let bytes = build_workspace_manifest(app, dest, active)?;
    let persist = app.services.persist_design.as_ref().ok_or("no host design storage")?;
    Ok(persist(dest.to_string(), bytes))
}

/// The manifest bytes a browser workspace save writes: the held workspace as the record's own model,
/// every member path made whole against `dest` by the one rule every link follows, the active member
/// recorded, and the record's rules checked first — exactly what the file-backed commands would have
/// written, so the save's provenance and semantics are unchanged.
fn build_workspace_manifest(app: &SolveApp, dest: &str, active: Option<&String>) -> Result<Vec<u8>, String> {
    let w = app.scwks.as_ref().ok_or("no workspace is open")?;
    let mut manifest = manifest_of(w)?;
    for member in &mut manifest.members {
        if let Some(path) = &member.path {
            member.path = Some(solidcraft_engine::cmd::stored(Some(dest), std::path::Path::new(path)));
        }
    }
    if let Some(active) = active {
        manifest.active = Some(ids::decode(active).ok_or_else(|| format!("the active member id is not a member id: {active}"))?);
    }
    manifest.validate().map_err(|e| e.to_string())?;
    solidcraft_engine::io::write_workspace(&manifest).map_err(|e| format!("{dest}: {e}"))
}

/// End a browser workspace save. On success the workspace is clean, takes its new backing path when
/// the save moved it, records the active member, and becomes recent; the control reply, if any, says
/// the save is durable. On failure the workspace stays dirty and open exactly as it was — its members
/// retryable, the manifest unwritten — and the control reply, if any, carries the error.
fn finish_workspace_save(app: &mut SolveApp, saving: WorkspaceSaving, result: Result<(), String>) {
    let WorkspaceSaving { kind, dest, active, members: _, manifest: _, reply, close_after, failure: _ } = saving;
    match result {
        Ok(()) => {
            if let Some(w) = app.scwks.as_mut() {
                if !matches!(kind, WorkspaceSaveKind::Save) {
                    w.path = Some(dest.clone());
                }
                w.dirty = false;
                if let Some(active) = active {
                    w.active = Some(active);
                }
                // The save wrote member files and the manifest: presence checks asked for before this
                // are stale.
                w.bump_check();
            }
            // A saved workspace is recent, the way a saved design is.
            app.home.add_recent(&dest);
            let value = match kind {
                WorkspaceSaveKind::SaveAs => {
                    let (id, name, member_count) =
                        app.scwks.as_ref().map_or((String::new(), String::new(), 0), |w| (w.id.clone(), w.name.clone(), w.members.len()));
                    json!({"id": id, "name": name, "path": dest, "member_count": member_count})
                }
                WorkspaceSaveKind::Save | WorkspaceSaveKind::First => json!({"saved": true, "path": dest}),
            };
            if let Some(reply) = reply {
                let _ = reply.send(json!({"ok": true, "result": value}));
            }
            // The close prompt's Save: the write is durable, so the workspace's member tabs close
            // with it — clean now that their writes are acknowledged, or asked about if one was
            // edited while the save was in flight. A failure never reaches here: the close simply
            // does not happen.
            if close_after {
                let member_paths = member_paths_of(app);
                if let Err(e) = close_member_tabs(app, &member_paths) {
                    app.set_status(e, true);
                }
            }
        }
        Err(e) => {
            app.set_status(e.clone(), true);
            if let Some(reply) = reply {
                let _ = reply.send(json!({"ok": false, "error": e}));
            }
        }
    }
}

/// A browser member creation under way. The blank design's file is written exclusively through host
/// storage — the storage's own state is asked, so a file another page created since this page started
/// is seen — and the member is recorded only once that write is acknowledged, so a member is never
/// recorded over a file the storage already held. It is held on [`SolveApp`] until the answer arrives
/// and is taken up by [`crate::save_job::tick`], the same lifecycle a design's host save runs on.
pub(crate) struct MemberCreating {
    ws_path: String,
    kind: String,
    name: String,
    /// The derived file the member sits beside the workspace.
    dest: String,
    /// The blank design's tab, found by its session identity when the write is answered.
    uid: u64,
    document_id: String,
    /// The scratch copy the bytes came from: its saved state is adopted once the write lands.
    copy: Session,
    done: Receiver<Result<(), String>>,
    /// The control reply, answered once the member is recorded or the creation refused.
    reply: Option<Sender<Value>>,
}

/// Start a browser member creation: the blank design opens in a tab of its own and its bytes come
/// from a scratch copy prepared for a host write — nothing reaches the engine's file queue — and the
/// host's exclusive create is asked for, refusing a file the storage already holds. The member is
/// recorded ([`tick_member_creating`]) only once that write is acknowledged, so a member is never
/// recorded over a file the create refused. The synchronous refusals — a busy operation, a disk
/// workspace, a path already in the session's view — are made here, so they answer immediately and
/// nothing is written. `reply`, when given, is answered once the member is recorded or the creation
/// refused, the way a design's host save answers its control caller.
pub(crate) fn start_member_create(app: &mut SolveApp, ws_path: String, kind: String, name: String, reply: Option<Sender<Value>>) -> Result<(), String> {
    if app.file_picker_busy() || app.docs.save_prompt_busy() || app.member_creating.is_some() || app.workspace_saving.is_some() {
        return Err("a file operation is in progress".into());
    }
    if app.scwks.is_none() {
        return Err("no workspace is open".into());
    }
    let dest = new_member_file_path(&ws_path, &kind, &name)?;
    // A blank design of its own, shown, as the synchronous create opens it; its bytes come from a
    // scratch copy, so the engine's file queue never sees the write.
    app.run("file.new", json!({"new_tab": true, "name": name.clone()})).map_err(|e| e.to_string())?;
    let (uid, document_id) = (app.session.uid, app.session.document_id.clone());
    let mut copy = app.session.scratch();
    copy.path = Some(dest.clone());
    copy.signing_allowed = true;
    copy.keep_print_faces = app.preferences.keep_print_faces;
    let params = crate::toolbar::provenance_params(app);
    let (_, bytes) = copy.prepare_host_save("file.save", &params).map_err(|e| format!("member `{name}` was not created ({e})"))?;
    let create = app.services.create_new_file.as_ref().ok_or("no host file creation")?;
    let done = create(dest.clone(), bytes);
    app.member_creating = Some(MemberCreating { ws_path, kind, name, dest, uid, document_id, copy, done, reply });
    Ok(())
}

/// Take up a browser member creation: once the host's exclusive create has been answered, the member
/// is recorded (or the refusal is reported). The write in flight keeps the creation pending across
/// ticks, the way a workspace save's writes do.
pub(crate) fn tick_member_creating(app: &mut SolveApp) {
    let Some(creating) = app.member_creating.take() else { return };
    let result = match creating.done.try_recv() {
        Ok(result) => result,
        Err(TryRecvError::Empty) => {
            app.member_creating = Some(creating);
            return;
        }
        Err(TryRecvError::Disconnected) => Err("the write to browser storage stopped".to_string()),
    };
    finish_member_create(app, creating, result);
}

/// End a browser member creation. On success the tab takes its saved state — its work is durable, its
/// tab clean — the member is recorded in the manifest exactly as the synchronous create records it,
/// and the reply (when given) carries the engine's answer. On refusal the member is not recorded, the
/// blank tab is closed when it still holds nothing, and the reply (when given) carries the error: the
/// file the storage already held is never touched.
fn finish_member_create(app: &mut SolveApp, creating: MemberCreating, result: Result<(), String>) {
    let MemberCreating { ws_path, kind, name, dest, uid, document_id, copy, reply, done: _ } = creating;
    match result {
        Ok(()) => {
            if let Some((_, owner)) = crate::documents::session_by_uid_mut(app, uid, &document_id) {
                owner.adopt_host_save(&copy, &name);
            }
            crate::save_job::adopt_saved_metadata(app, uid, &document_id, None);
            match record_member(app, &ws_path, &kind, &name, &dest) {
                Ok(value) => {
                    if let Some(reply) = reply {
                        let _ = reply.send(json!({"ok": true, "result": value}));
                    }
                }
                Err(e) => {
                    app.set_status(e.clone(), true);
                    if let Some(reply) = reply {
                        let _ = reply.send(json!({"ok": false, "error": e}));
                    }
                }
            }
        }
        Err(e) => {
            close_refused_member_tab(app, uid, &document_id);
            let e = format!("member `{name}` was not created ({e}); the workspace is unchanged");
            app.set_status(e.clone(), true);
            if let Some(reply) = reply {
                let _ = reply.send(json!({"ok": false, "error": e}));
            }
        }
    }
}

/// Close the blank tab a refused creation opened, when it still holds that blank design and nothing
/// has been edited into it: a refusal leaves no stray tab, and never one holding the user's work. A
/// tab the user has moved on from or edited is left exactly as it is.
fn close_refused_member_tab(app: &mut SolveApp, uid: u64, document_id: &str) {
    let blank = |s: &Session| !s.is_dirty() && s.path.is_none() && s.doc.features.is_empty();
    if app.session.uid == uid && app.session.document_id == document_id && blank(&app.session) {
        crate::documents::close(app, app.docs.active, true);
    }
}

/// `workspace.close`: a workspace that has never been saved asks first ([`close_unsaved`]); one
/// saved on a file closes its open member tabs through the ordinary close prompts (save / don't
/// save / cancel — reused, no parallel prompt system), and is forgotten once that flow finishes.
/// Cancel leaves the workspace and its tabs exactly as they were. Clean member tabs close without
/// a prompt; tabs that are not members are left open.
pub(crate) fn close_workspace(app: &mut SolveApp, params: &Value) -> Result<Value, String> {
    let (unsaved, member_paths) = {
        let ws = app.scwks.as_ref().ok_or("no workspace is open")?;
        check_save_path(ws, params)?;
        (ws.dirty, ws.members.iter().filter_map(|m| m.path.clone()).collect::<Vec<String>>())
    };
    if unsaved {
        return close_unsaved(app);
    }
    close_member_tabs(app, &member_paths)?;
    Ok(json!({"closed": true}))
}

/// The closing question for a workspace that has never been saved: Save runs the first-Save flow
/// and closes the workspace only when the write went through, Don't Save closes it without
/// writing — its member files stay on disk — and Cancel leaves it and its tabs exactly as they
/// were ([`answer_workspace_close`]). The question is raised here and answered from the tree
/// panel's close, the confirmation control ([`workspace_close_prompt`]) or the control channel.
fn close_unsaved(app: &mut SolveApp) -> Result<Value, String> {
    if app.file_picker_busy() || app.docs.save_prompt_busy() {
        return Err("finish the current operation before closing the workspace".to_string());
    }
    if let Some(w) = app.scwks.as_mut() {
        w.close_pending = true;
    }
    Ok(json!({"close_pending": true}))
}

/// Close the workspace's member tabs through the ordinary close prompts and forget the workspace
/// once that flow finishes; with no member tab open there is nothing to prompt for and the
/// workspace is simply forgotten. A picker or a save prompt under way refuses, changing nothing.
fn close_member_tabs(app: &mut SolveApp, member_paths: &[String]) -> Result<(), String> {
    let mut tabs: Vec<usize> = member_paths.iter().filter_map(|p| crate::documents::tab_of_path(app, p)).collect();
    tabs.sort_unstable();
    tabs.dedup();
    if tabs.is_empty() {
        app.scwks = None;
        return Ok(());
    }
    if app.file_picker_busy() || app.docs.save_prompt_busy() {
        return Err("finish the current operation before closing the workspace".to_string());
    }
    if let Some(w) = app.scwks.as_mut() {
        w.closing = true;
    }
    crate::documents::close_many(app, tabs);
    Ok(())
}

/// The open workspace's member file paths, for the close flow.
fn member_paths_of(app: &SolveApp) -> Vec<String> {
    app.scwks.as_ref().map_or(Vec::new(), |w| w.members.iter().filter_map(|m| m.path.clone()).collect())
}

/// Act on the closing question for a workspace that has never been saved (also the control
/// channel's `ui.documents {answer}` while [`OpenWorkspace::close_pending`] stands): Save runs the
/// first-Save flow — the Save As picker asks for a place — and closes the workspace only when the
/// write went through; Don't Save closes it without writing, its member files staying on disk;
/// Cancel leaves the workspace and its tabs exactly as they were. A cancelled picker or a write
/// that fails leaves the workspace unsaved and open, and the close simply does not happen.
pub(crate) fn answer_workspace_close(app: &mut SolveApp, answer: Answer) {
    if !app.scwks.as_ref().is_some_and(|w| w.close_pending) {
        return;
    }
    match answer {
        Answer::Cancel => {
            if let Some(w) = app.scwks.as_mut() {
                w.close_pending = false;
            }
        }
        Answer::DontSave => {
            if let Some(w) = app.scwks.as_mut() {
                w.close_pending = false;
            }
            let member_paths = member_paths_of(app);
            if let Err(e) = close_member_tabs(app, &member_paths) {
                app.set_status(e, true);
            }
        }
        Answer::Save => {
            if let Some(w) = app.scwks.as_mut() {
                w.close_pending = false;
            }
            // The first-Save flow, then the close: the workspace takes its backing path only when
            // the write went through, and only then do its member tabs close with it.
            let default = first_save_default_name(app);
            app.pick_save(&default, &[solidcraft_engine::io::WORKSPACE_EXT], |app, chosen| {
                let Some(path) = chosen else { return };
                // The browser's first Save goes through host storage and is durable before the
                // close: the save starts here and [`tick_workspace_saving`] completes it, closing
                // the member tabs only once the manifest write is acknowledged. The native one
                // writes synchronously, as it always has.
                if app.services.persist_design.is_some() {
                    if let Err(e) = start_workspace_save(app, WorkspaceSaveKind::First, path, None, true) {
                        app.set_status(e, true);
                    }
                    return;
                }
                if let Err(e) = first_save(app, &path) {
                    app.set_status(e, true);
                    return;
                }
                let member_paths = member_paths_of(app);
                if let Err(e) = close_member_tabs(app, &member_paths) {
                    app.set_status(e, true);
                }
            });
        }
    }
}

/// The closing question for a workspace that has never been saved: the same Save / Don't Save /
/// Cancel the design tabs get ([`crate::documents::prompt`]), over the workspace itself, from this
/// same confirmation control — no parallel prompt. Shown while [`OpenWorkspace::close_pending`]
/// stands; answering runs [`answer_workspace_close`].
pub(crate) fn workspace_close_prompt(app: &mut SolveApp, ctx: &egui::Context) {
    let name = app.scwks.as_ref().map_or_else(String::new, |w| w.name.clone());
    let name_display = crate::i18n::tr_name(&name);
    let title = tr!("document.save_changes", name = &name_display);
    let detail = tr!("document.unsaved_changes", name = &name_display);
    let (closed, action) = ui_kit::Confirm::new(egui::Id::unique("sc_workspace_close"), "status_warning", &title)
        .tone(ui_kit::Tone::Warning)
        .actions(tr!("ui.save"), tr!("ui.cancel"), Some(tr!("ui.don_t_save")))
        .secondary_left()
        .detail("")
        .selected(ui_kit::Action::Ok)
        .show(ctx, true, |ui| {
            ui_kit::text(ui, &detail, ui_kit::Text::Report("unsaved", false));
        });
    let mut answer = match action {
        ui_kit::Action::Ok => Some(Answer::Save),
        ui_kit::Action::Apply => Some(Answer::DontSave),
        ui_kit::Action::Cancel => Some(Answer::Cancel),
        ui_kit::Action::None if closed => Some(Answer::Cancel),
        ui_kit::Action::None => None,
    };
    if ctx.input(|x| x.key_pressed(egui::Key::Escape)) {
        answer = Some(Answer::Cancel);
        app.esc_handled = true;
    }
    if let Some(a) = answer {
        answer_workspace_close(app, a);
    }
}

/// The removal question for a member of the open workspace: the member leaves the manifest and the
/// tree, its design file staying on disk (§4.5: removal never deletes files), and a dirty member
/// design takes the ordinary close prompts after it. Answering runs [`remove_member`]; Cancel — and
/// a click outside the question — changes nothing. Shown while [`OpenWorkspace::remove_pending`]
/// stands, from the same confirmation control the tabs use ([`crate::documents::prompt`]).
pub(crate) fn remove_member_prompt(app: &mut SolveApp, ctx: &egui::Context) {
    let Some(id) = app.scwks.as_ref().and_then(|w| w.remove_pending.clone()) else { return };
    // The member is gone some other way: the question ends with it.
    let Some(member) = app.scwks.as_ref().and_then(|w| w.members.iter().find(|m| m.id == id).cloned()) else {
        if let Some(w) = app.scwks.as_mut() {
            w.remove_pending = None;
        }
        return;
    };
    let name_display = crate::i18n::tr_name(&member.name);
    let title = tr!("ui.workspace_member_remove_title", name = &name_display);
    let detail = tr!("ui.workspace_member_remove_note", name = &name_display);
    let (closed, action) = ui_kit::Confirm::new(egui::Id::unique("sc_workspace_member_remove"), "status_warning", &title)
        .tone(ui_kit::Tone::Warning)
        .actions(tr!("ui.workspace_member_remove"), tr!("ui.cancel"), None)
        .detail("")
        .selected(ui_kit::Action::Ok)
        .show(ctx, true, |ui| {
            ui_kit::text(ui, &detail, ui_kit::Text::Report("remove", false));
        });
    let mut remove = match action {
        ui_kit::Action::Ok => Some(true),
        ui_kit::Action::Cancel | ui_kit::Action::Apply => Some(false),
        ui_kit::Action::None if closed => Some(false),
        ui_kit::Action::None => None,
    };
    if ctx.input(|x| x.key_pressed(egui::Key::Escape)) {
        remove = Some(false);
        app.esc_handled = true;
    }
    if let Some(remove) = remove {
        if let Some(w) = app.scwks.as_mut() {
            w.remove_pending = None;
        }
        if remove && let Err(e) = remove_member(app, &json!({"id": &id})) {
            app.set_status(e, true);
        }
    }
}

/// A workspace close's member tabs are all closed: the close batch is spent, so the workspace is
/// forgotten. Called from the close machinery ([`crate::documents`]) when its batch finishes.
pub(crate) fn close_flow_finished(app: &mut SolveApp) {
    if app.scwks.as_ref().is_some_and(|w| w.closing) {
        app.scwks = None;
    }
}

/// A workspace close was cancelled, or its Save did not go through: the workspace stays open with
/// the tabs that are still open. Called from the close machinery ([`crate::documents`]) when its
/// batch is abandoned.
pub(crate) fn close_flow_aborted(app: &mut SolveApp) {
    if let Some(w) = app.scwks.as_mut() {
        w.closing = false;
    }
}

/// The workspace tree panel: the workspace name over its members grouped by kind, each row opening
/// its design in a tab. The active member is marked, and a member whose file is missing says so.
/// Picking a row runs the same open-and-switch machinery the tabs use ([`OpenWorkspace::open_member`]);
/// right-clicking a row opens its menu ([`member_items`]), and the panel header's add button opens
/// the add-member menu ([`add_member_items`]). The panel shows only while a workspace is open
/// ([`crate::panel_runtime`]'s `Product::Workspace`).
pub(crate) fn panel_contents(app: &mut SolveApp, ui: &mut egui::Ui) {
    // The manifest is read out and cloned first: opening a member borrows the app mutably, and the
    // rows below paint from the clone, so the two borrows never overlap.
    let Some((name, members, active)) = app.scwks.as_ref().map(|w| (w.name.clone(), w.members.clone(), w.active.clone())) else {
        return;
    };
    ui.strong(&name);
    // Measured after the name so its height is in the extent: the panel is sized to the name and the
    // rows together, and the last row keeps its whole interactive region inside the scroll area.
    let top = ui.cursor().top();
    let output = egui::ScrollArea::vertical().id_salt("sc_workspace_members").auto_shrink([false, false]).show(ui, |ui| {
        for (kind, heading) in [
            ("part_studio", solidcraft_ui_text::tr_by_id("ui.workspace_kind_part_studio")),
            ("assembly", solidcraft_ui_text::tr_by_id("ui.workspace_kind_assembly")),
            ("drawing", solidcraft_ui_text::tr_by_id("ui.workspace_kind_drawing")),
        ] {
            let group: Vec<&Member> = members.iter().filter(|m| m.kind == kind).collect();
            if group.is_empty() {
                continue;
            }
            ui.add_space(6.0);
            ui.weak(heading);
            for member in group {
                let is_active = active.as_deref() == Some(member.id.as_str());
                let mut label = member.name.clone();
                if !member.exists {
                    label.push_str(" (");
                    label.push_str(solidcraft_ui_text::tr_by_id("ui.workspace_member_missing"));
                    label.push(')');
                }
                // The shared tree row is the kit's selectable-row control: it marks the active member,
                // fades a member whose file is missing, and publishes a stable handle per row.
                let row = crate::ui_kit::Row {
                    label: &label,
                    name: true,
                    selected: is_active,
                    dim: !member.exists,
                    handle: Some(member.id.as_str()),
                    ..Default::default()
                };
                let response = crate::ui_kit::tree_row(ui, ui.scope_id().with(member.id.as_str()), &row);
                if let Some(rect) = response.rect {
                    crate::scenario::publish_handle(&format!("workspace:member:{}", member.id), rect.center());
                }
                if response.clicked
                    && let Err(e) = OpenWorkspace::open_member(app, &member.id)
                {
                    app.set_status(e, true);
                }
                // The row's right-click opens the member's menu: the same lifecycle functions the
                // commands run, offered as Open, Set Active, Rename, Move and Remove.
                if let Some(pos) = response.secondary {
                    crate::context_menu::open_for(app, pos, crate::context_menu::Target::WorkspaceMember { id: member.id.clone() });
                }
            }
        }
    });
    crate::panel_runtime::report_content_extent(ui, top, output.content_size.y, true);
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::OpenWorkspace;
    use crate::scenario::Harness;

    /// A member design file on disk, made by a scratch session of its own.
    fn write_member_design(h: &Harness, name: &str) -> String {
        let path = h.dir.join(name);
        let path = path.to_str().expect("the temp path is utf-8").to_string();
        let mut source = solidcraft_engine::Session::default();
        source.execute("solid.box", &json!({"length": 10, "width": 20, "height": 30})).unwrap();
        source.execute("file.save", &json!({"path": path})).unwrap();
        path
    }

    /// A workspace file with two members: one whose design is on disk, one whose file is not. The
    /// on-disk member is the active one. Returns the workspace path and the two member ids.
    fn write_workspace(h: &Harness, active_first: bool) -> (String, String, String, String) {
        let ws = h.dir.join("test.scwks");
        let ws = ws.to_str().unwrap().to_string();
        let present = write_member_design(h, "present.sc");
        let missing = h.dir.join("missing.sc");
        let missing = missing.to_str().unwrap().to_string();
        let mut s = solidcraft_engine::Session::default();
        s.execute("workspace.new", &json!({"name": "Test workspace", "path": ws})).unwrap();
        let first = s.execute("workspace.add_member", &json!({"path": ws, "kind": "part_studio", "name": "Present", "file": present}))
            .unwrap()["member"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let second = s.execute("workspace.add_member", &json!({"path": ws, "kind": "part_studio", "name": "Missing", "file": missing}))
            .unwrap()["member"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let active = if active_first { first.clone() } else { second.clone() };
        s.execute("workspace.set_active", &json!({"path": ws, "id": active})).unwrap();
        (ws, first, second, present)
    }

    /// Opening a workspace holds its manifest beside the tabs, lists both members with their kinds
    /// and names, reports the missing one, and opens the active member's design in a tab.
    #[test]
    fn opening_a_workspace_loads_its_members_and_opens_the_active_one() {
        let mut h = Harness::new();
        let (ws, present_id, missing_id, present) = write_workspace(&h, true);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        let w = h.app.scwks.as_ref().expect("the workspace is open");
        assert_eq!(w.path.as_deref(), Some(ws.as_str()));
        assert_eq!(w.name, "Test workspace");
        assert_eq!(w.members.len(), 2);
        assert_eq!(w.members[0].name, "Present");
        assert_eq!(w.members[0].kind, "part_studio");
        assert_eq!(w.members[1].name, "Missing");
        // The engine reports missing members by name.
        assert_eq!(w.missing, vec!["Missing".to_string()]);
        assert_eq!(w.active.as_deref(), Some(present_id.as_str()));
        assert!(!w.dirty);
        // The active member's design is open in a tab; the missing one is not.
        assert!(crate::documents::uses_file(&h.app, &present), "the active member opened in a tab");
        let missing_member = w.members.iter().find(|m| m.id == missing_id).unwrap();
        assert!(!OpenWorkspace::member_open(&h.app, missing_member));
    }

    /// An active member whose file is missing does not block the open: the workspace is held, the
    /// member is listed as missing, no tab opens, and the call is not an error.
    #[test]
    fn a_missing_active_member_does_not_block_the_open() {
        let mut h = Harness::new();
        let (ws, _present_id, missing_id, _present) = write_workspace(&h, false);
        let reply = h.app.run("workspace.open", json!({"path": ws})).unwrap();
        assert_eq!(reply["missing"].as_array().unwrap().len(), 1);
        let w = h.app.scwks.as_ref().expect("the workspace is open");
        assert_eq!(w.active.as_deref(), Some(missing_id.as_str()));
        // The engine reports missing members by name.
        assert_eq!(w.missing, vec!["Missing".to_string()]);
        // No design tab was opened for the missing member: only the app's starting blank design.
        assert!(h.app.scwks.as_ref().unwrap().members.iter().all(|m| !OpenWorkspace::member_open(&h.app, m)));
    }

    /// Opening a member by id opens its design in a tab and makes it active; a member with no file
    /// on disk is refused and opens nothing.
    #[test]
    fn opening_a_member_by_id_opens_its_tab() {
        let mut h = Harness::new();
        let (ws, present_id, missing_id, present) = write_workspace(&h, true);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        // The present member is already open from the active-member open; opening it again switches
        // to its tab rather than making a second copy.
        let tabs_before = h.app.docs.count();
        crate::scwks::OpenWorkspace::open_member(&mut h.app, &present_id).unwrap();
        assert_eq!(h.app.docs.count(), tabs_before, "an already-open member does not duplicate its tab");
        assert_eq!(h.app.scwks.as_ref().unwrap().active.as_deref(), Some(present_id.as_str()));
        assert!(crate::documents::uses_file(&h.app, &present));
        // The missing member is refused.
        assert!(crate::scwks::OpenWorkspace::open_member(&mut h.app, &missing_id).is_err());
    }

    /// A manifest that will not read is a clear error and leaves the app usable: no workspace is
    /// held, and the design that was open is untouched.
    #[test]
    fn a_corrupt_manifest_is_an_error_and_leaves_the_app_usable() {
        let mut h = Harness::new();
        let corrupt = h.dir.join("corrupt.scwks");
        std::fs::write(&corrupt, b"not a workspace container").unwrap();
        let corrupt = corrupt.to_str().unwrap().to_string();
        let before = h.app.session.uid;
        assert!(h.app.run("workspace.open", json!({"path": corrupt})).is_err());
        assert!(h.app.scwks.is_none(), "no workspace is held after a refusal");
        assert_eq!(h.app.session.uid, before, "the open design is untouched");
    }

    /// A workspace a user opens is recent, the way a design is: the Start page lists it, so it can
    /// be opened again from there.
    #[test]
    fn opening_a_workspace_makes_it_recent() {
        let mut h = Harness::new();
        let (ws, _present_id, _missing_id, _present) = write_workspace(&h, true);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        assert!(h.app.home.recent.iter().any(|p| crate::documents::same_path(p, &ws)), "the workspace is recent");
    }

    /// One workspace is open at a time: opening another while one is open is refused, keeping the
    /// open workspace and its tabs, and the reason says why.
    #[test]
    fn opening_another_workspace_is_refused_while_one_is_open() {
        let mut h = Harness::new();
        let (ws, _present_id, _missing_id, _present) = write_workspace(&h, true);
        let second = make_workspace(&h, "second.scwks");
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        let err = h.app.run("workspace.open", json!({"path": second})).unwrap_err();
        assert!(err.contains("close the open workspace"), "{err}");
        assert!(h.app.scwks.as_ref().is_some_and(|w| w.path.as_deref() == Some(ws.as_str())), "the open workspace is kept");
    }

    /// Reopening the workspace that is already open re-reads it in place: the manifest is taken
    /// from the file again, the member tabs are the same workspace's and are kept, and no second
    /// workspace state is made.
    #[test]
    fn reopening_the_same_workspace_refreshes_it_in_place() {
        let mut h = Harness::new();
        let (ws, present_id, _missing_id, present) = write_workspace(&h, true);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        assert!(crate::documents::uses_file(&h.app, &present));
        let tabs_before = h.app.docs.count();
        // The manifest changes behind the app's back: a member is added to the file.
        add_member_engine(&ws, "assembly", "Added", None);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        let w = h.app.scwks.as_ref().expect("the workspace is open");
        assert_eq!(w.members.len(), 3, "the re-read manifest holds the added member");
        assert!(w.members.iter().any(|m| m.name == "Added"));
        assert!(w.members.iter().any(|m| m.id == present_id));
        assert_eq!(h.app.docs.count(), tabs_before, "the member tabs are kept, not duplicated");
        assert!(crate::documents::uses_file(&h.app, &present));
    }

    /// `doc.open` on a workspace file opens the workspace, not a design: the window intercepts it
    /// the way it answers `document.list`, and the engine's `doc.open` — which refuses a `.scwks` —
    /// never runs.
    #[test]
    fn doc_open_on_a_workspace_file_opens_the_workspace() {
        let mut h = Harness::new();
        let (ws, _present_id, _missing_id, present) = write_workspace(&h, true);
        h.app.run("doc.open", json!({"path": ws})).unwrap();
        assert!(h.app.scwks.as_ref().is_some_and(|w| w.path.as_deref() == Some(ws.as_str())), "the workspace opened");
        assert!(crate::documents::uses_file(&h.app, &present), "the active member opened in a tab");
        assert!(!crate::documents::uses_file(&h.app, &ws), "the workspace itself is never a design tab");
    }

    /// A `.scwks` opened interactively — the Start page's Open, a recent entry, a dropped file —
    /// all come through `file_load::begin`, and the window answers it as a workspace, never as a
    /// design to load.
    #[test]
    fn an_interactively_opened_workspace_opens_as_a_workspace() {
        let mut h = Harness::new();
        let (ws, _present_id, _missing_id, present) = write_workspace(&h, true);
        crate::file_load::begin(&mut h.app, &ws, false);
        let w = h.app.scwks.as_ref().expect("the workspace is open");
        assert_eq!(w.path.as_deref(), Some(ws.as_str()));
        assert!(crate::documents::uses_file(&h.app, &present), "the active member opened in a tab");
        assert!(!crate::documents::uses_file(&h.app, &ws), "the workspace itself is never a design tab");
    }

    /// Wait for the workspace's member checks to answer (tests only): the thread's stat lands
    /// asynchronously, and the assertions below need the generation's batch settled.
    #[cfg(not(target_arch = "wasm32"))]
    fn settle_member_checks(h: &mut Harness) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while std::time::Instant::now() < deadline {
            crate::scwks::ask_member_presence(&mut h.app, &h.ctx);
            let pending = h.app.scwks.as_ref().is_some_and(|w| !w.check_rx.is_empty());
            if !pending {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the member checks did not answer");
    }

    /// A member's file that goes missing while the workspace is open is found off the window
    /// thread — the save's re-check, not a stat on the frame — and the tree's flag and the missing
    /// names follow the answer. The other members stay as they were.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_member_file_that_goes_missing_is_found_off_the_thread() {
        let mut h = Harness::new();
        let (ws, present_id, _missing_id, present) = write_workspace(&h, true);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        settle_member_checks(&mut h);
        let member = |h: &Harness, id: &str| h.app.scwks.as_ref().unwrap().members.iter().find(|m| m.id == id).unwrap().exists;
        assert!(member(&h, &present_id), "the file is there at the open's check");
        // The file goes away while the app runs; the save re-checks presence off the thread.
        std::fs::remove_file(&present).unwrap();
        h.app.run("workspace.save", json!({"path": ws})).unwrap();
        settle_member_checks(&mut h);
        assert!(!member(&h, &present_id), "the missing file is found off the thread");
        let w = h.app.scwks.as_ref().unwrap();
        assert!(w.missing.iter().any(|name| name == "Present"), "the missing name is reported: {:?}", w.missing);
        // The member that was missing all along is still missing, and its design stays closed.
        assert!(!member(&h, &_missing_id));
    }

    /// A generation's members are asked for once: once the batch has settled, the next frames do
    /// not stat the same files again — an open workspace does not check its members every frame.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn presence_checks_are_asked_once_per_generation() {
        let mut h = Harness::new();
        let (ws, _present_id, _missing_id, _present) = write_workspace(&h, true);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        settle_member_checks(&mut h);
        let checked = h.app.scwks.as_ref().unwrap().checked.len();
        assert_eq!(checked, 2, "both members were asked for in the open's generation");
        // More frames with nothing changed: no new batch is asked for.
        for _ in 0..5 {
            crate::scwks::ask_member_presence(&mut h.app, &h.ctx);
        }
        assert!(h.app.scwks.as_ref().unwrap().check_rx.is_empty(), "no second batch for a settled generation");
        assert_eq!(h.app.scwks.as_ref().unwrap().checked.len(), 2);
    }

    /// An answer from an older generation is dropped: a member operation between the ask and the
    /// answer must not let the stale result overwrite the newer truth the held state carries.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_stale_presence_answer_is_dropped() {
        let mut h = Harness::new();
        let (ws, present_id, _missing_id, _present) = write_workspace(&h, true);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        settle_member_checks(&mut h);
        // A check in flight from the settled generation answers "the file is gone" — injected
        // here, so the drop is deterministic rather than a race with the thread.
        let (tx, rx) = std::sync::mpsc::channel();
        let stale = h.app.scwks.as_ref().unwrap().check_generation;
        h.app.scwks.as_mut().unwrap().check_rx.push(rx);
        tx.send((stale, vec![(present_id.clone(), false)])).unwrap();
        // The generation moves on before the answer is drained, and every member is settled in it:
        // the stale answer is the only thing that could change the held state, and it must not.
        {
            let w = h.app.scwks.as_mut().unwrap();
            w.check_generation += 1;
            w.checked.insert(present_id.clone());
        }
        crate::scwks::ask_member_presence(&mut h.app, &h.ctx);
        let member = h.app.scwks.as_ref().unwrap().members.iter().find(|m| m.id == present_id).unwrap();
        assert!(member.exists, "the stale answer did not overwrite the held truth");
        assert!(h.app.scwks.as_ref().unwrap().check_rx.is_empty(), "the stale receiver is dropped with its answer");
    }

    /// A member is found by the path its tab holds: the member's own path verbatim answers even
    /// when another member comes before it — the text pass the tab strip's frame takes.
    #[test]
    fn a_member_is_found_by_its_path_verbatim_even_when_another_member_comes_first() {
        let mut h = Harness::new();
        let ws = make_workspace(&h, "verbatim.scwks");
        add_member_engine(&ws, "part_studio", "First", None);
        let second = write_member_design(&h, "second.sc");
        let second_id = add_member_engine(&ws, "part_studio", "Second", Some(&second));
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        let member = crate::scwks::member_at_path(&h.app, &second).expect("the member is in the open workspace");
        assert_eq!(member.id, second_id);
        assert_eq!(member.name, "Second");
        assert!(member.exists, "the member's file is on disk");
    }

    /// A spelling that is one file on disk but not in text still finds its member: the scan behind
    /// the verbatim pass decides it the way it always has, through the one rule paths are compared by.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn an_equivalent_spelling_of_a_member_path_still_finds_the_member() {
        let mut h = Harness::new();
        let (ws, present_id, _missing_id, present) = write_workspace(&h, true);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        let name = std::path::Path::new(&present).file_name().expect("the member file has a name");
        let dotted = h.dir.join(".").join(name);
        let dotted = dotted.to_str().expect("the path is utf-8").to_string();
        assert_ne!(dotted, present, "the spelling is not the member's verbatim path");
        let member = crate::scwks::member_at_path(&h.app, &dotted).expect("the spelling names one of the members' files");
        assert_eq!(member.id, present_id);
    }

    /// A design that is not a member is none, by any spelling: the verbatim pass finds no member's
    /// own path and the scan finds no member one file with, so the design keeps its own state.
    #[test]
    fn a_file_that_is_not_a_member_is_none() {
        let mut h = Harness::new();
        let (ws, _present_id, _missing_id, _present) = write_workspace(&h, true);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        let other = write_member_design(&h, "other.sc");
        assert!(crate::scwks::member_at_path(&h.app, &other).is_none(), "a design outside the workspace is not a member");
    }

    /// A workspace file with no members, saved at `name` in the harness folder. Returns its path.
    fn make_workspace(h: &Harness, name: &str) -> String {
        let ws = h.dir.join(name);
        let ws = ws.to_str().unwrap().to_string();
        let mut s = solidcraft_engine::Session::default();
        s.execute("workspace.new", &json!({"name": "Test workspace", "path": ws})).unwrap();
        ws
    }

    /// Add a member through the engine (setup, before the workspace is open), returning its id.
    fn add_member_engine(ws: &str, kind: &str, name: &str, file: Option<&str>) -> String {
        let mut s = solidcraft_engine::Session::default();
        let params = json!({"path": ws, "kind": kind, "name": name, "file": file});
        s.execute("workspace.add_member", &params).unwrap()["member"]["id"].as_str().unwrap().to_string()
    }

    /// The held members' names, in order.
    fn held_names(h: &Harness) -> Vec<String> {
        h.app.scwks.as_ref().unwrap().members.iter().map(|m| m.name.clone()).collect()
    }

    /// Adding a member from an existing file records it in the manifest and opens its design.
    #[test]
    fn adding_an_existing_member_records_it_and_opens_its_design() {
        let mut h = Harness::new();
        let ws = make_workspace(&h, "proj.scwks");
        let part = write_member_design(&h, "part.sc");
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        h.app.run("workspace.add_member", json!({"path": ws, "kind": "part_studio", "name": "Bracket", "file": part})).unwrap();
        let w = h.app.scwks.as_ref().unwrap();
        assert_eq!(w.members.len(), 1);
        assert_eq!(w.members[0].name, "Bracket");
        assert!(w.members[0].exists);
        // The manifest on disk holds the member.
        let mut s = solidcraft_engine::Session::default();
        let listed = s.execute("workspace.list", &json!({"path": ws})).unwrap();
        assert_eq!(listed["members"].as_array().unwrap().len(), 1);
        // The added member's design opened in a tab.
        assert!(crate::documents::uses_file(&h.app, &part), "the added member's design opened");
    }

    /// Adding a member with no file creates a new design beside the workspace, records it, and
    /// opens it.
    #[test]
    fn adding_a_member_without_a_file_creates_a_new_design() {
        let mut h = Harness::new();
        let ws = make_workspace(&h, "proj.scwks");
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        h.app.run("workspace.add_member", json!({"path": ws, "kind": "part_studio", "name": "Bracket"})).unwrap();
        let w = h.app.scwks.as_ref().unwrap();
        assert_eq!(w.members.len(), 1);
        let derived = w.members[0].path.clone().expect("the new member has a file");
        assert!(derived.ends_with("proj-Bracket.sc"), "the file is named after the workspace and member: {derived}");
        assert!(std::path::Path::new(&derived).exists(), "the new design file was created");
        assert!(crate::documents::uses_file(&h.app, &derived), "the new design opened");
    }

    /// Creating a member whose derived file already exists is refused, and nothing is added.
    #[test]
    fn creating_a_member_whose_file_exists_is_refused() {
        let mut h = Harness::new();
        let ws = make_workspace(&h, "proj.scwks");
        let existing = h.dir.join("proj-Clash.sc");
        std::fs::write(&existing, b"already here").unwrap();
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        let err = h.app.run("workspace.add_member", json!({"path": ws, "kind": "part_studio", "name": "Clash"})).unwrap_err();
        assert!(err.contains("already"), "the collision is refused: {err}");
        assert_eq!(h.app.scwks.as_ref().unwrap().members.len(), 0, "nothing was added");
    }

    /// Renaming a member changes only the manifest entry; the design file is untouched.
    #[test]
    fn renaming_a_member_is_a_manifest_only_change() {
        let mut h = Harness::new();
        let ws = make_workspace(&h, "proj.scwks");
        let part = write_member_design(&h, "part.sc");
        let id = add_member_engine(&ws, "part_studio", "Before", Some(&part));
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        h.app.run("workspace.rename_member", json!({"path": ws, "id": id, "name": "After"})).unwrap();
        assert_eq!(held_names(&h), vec!["After".to_string()]);
        let mut s = solidcraft_engine::Session::default();
        let listed = s.execute("workspace.list", &json!({"path": ws})).unwrap();
        assert_eq!(listed["members"][0]["name"], json!("After"));
        // The design's file is unchanged.
        assert!(std::path::Path::new(&part).exists());
    }

    /// Removing a member drops it from the manifest, closes its tab, and keeps its file on disk.
    #[test]
    fn removing_a_member_keeps_its_file_and_closes_its_tab() {
        let mut h = Harness::new();
        let ws = make_workspace(&h, "proj.scwks");
        let part = write_member_design(&h, "part.sc");
        let id = add_member_engine(&ws, "part_studio", "Bracket", Some(&part));
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        OpenWorkspace::open_member(&mut h.app, &id).unwrap();
        assert!(crate::documents::uses_file(&h.app, &part), "the member's design is open");
        h.app.run("workspace.remove_member", json!({"path": ws, "id": id})).unwrap();
        assert_eq!(h.app.scwks.as_ref().unwrap().members.len(), 0);
        let mut s = solidcraft_engine::Session::default();
        let listed = s.execute("workspace.list", &json!({"path": ws})).unwrap();
        assert_eq!(listed["members"].as_array().unwrap().len(), 0);
        assert!(std::path::Path::new(&part).exists(), "removal never deletes the file");
        assert!(!crate::documents::uses_file(&h.app, &part), "the member's tab closed");
    }

    /// Removing a member whose design has unsaved changes asks before closing its tab.
    #[test]
    fn removing_a_member_with_unsaved_changes_asks_first() {
        let mut h = Harness::new();
        let ws = make_workspace(&h, "proj.scwks");
        let part = write_member_design(&h, "part.sc");
        let id = add_member_engine(&ws, "part_studio", "Bracket", Some(&part));
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        OpenWorkspace::open_member(&mut h.app, &id).unwrap();
        h.app.run("solid.box", json!({"length": 1, "width": 1, "height": 1})).unwrap();
        assert!(h.app.session.is_dirty());
        h.app.run("workspace.remove_member", json!({"path": ws, "id": id})).unwrap();
        // The manifest no longer lists it, but the dirty tab is asking before it closes.
        assert_eq!(h.app.scwks.as_ref().unwrap().members.len(), 0);
        assert!(h.app.docs.closing.is_some(), "the dirty tab asks");
        assert!(crate::documents::uses_file(&h.app, &part), "the tab is still open while it asks");
    }

    /// Reordering a member moves it in the manifest and in the held tree.
    #[test]
    fn reordering_a_member_moves_it_in_the_manifest_and_tree() {
        let mut h = Harness::new();
        let ws = make_workspace(&h, "proj.scwks");
        let p1 = write_member_design(&h, "one.sc");
        let p2 = write_member_design(&h, "two.sc");
        let id1 = add_member_engine(&ws, "part_studio", "One", Some(&p1));
        let id2 = add_member_engine(&ws, "part_studio", "Two", Some(&p2));
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        assert_eq!(held_names(&h), vec!["One".to_string(), "Two".to_string()]);
        h.app.run("workspace.reorder_member", json!({"path": ws, "id": id2, "before": id1})).unwrap();
        assert_eq!(held_names(&h), vec!["Two".to_string(), "One".to_string()]);
        let mut s = solidcraft_engine::Session::default();
        let listed = s.execute("workspace.list", &json!({"path": ws})).unwrap();
        let names: Vec<String> = listed["members"].as_array().unwrap().iter().map(|m| m["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(names, vec!["Two".to_string(), "One".to_string()]);
    }

    /// Saving a workspace saves the member designs and writes the shown member as active.
    #[test]
    fn saving_a_workspace_saves_member_designs_and_syncs_active() {
        let mut h = Harness::new();
        let ws = make_workspace(&h, "proj.scwks");
        let part = write_member_design(&h, "part.sc");
        let id = add_member_engine(&ws, "part_studio", "Bracket", Some(&part));
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        OpenWorkspace::open_member(&mut h.app, &id).unwrap();
        h.app.run("solid.box", json!({"length": 2, "width": 2, "height": 2})).unwrap();
        assert!(h.app.session.is_dirty(), "the member design has unsaved changes");
        h.app.run("workspace.save", json!({"path": ws})).unwrap();
        assert!(!h.app.session.is_dirty(), "the member design was saved");
        assert_eq!(h.app.scwks.as_ref().unwrap().active.as_deref(), Some(id.as_str()), "the shown member is active");
    }

    /// Save As writes the manifest to the new path and keeps each member naming the same file.
    #[test]
    fn save_as_rebases_members_to_the_new_workspace_file() {
        let mut h = Harness::new();
        let ws = make_workspace(&h, "proj.scwks");
        let part = write_member_design(&h, "part.sc");
        add_member_engine(&ws, "part_studio", "Bracket", Some(&part));
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        let new_ws = h.dir.join("moved.scwks");
        let new_ws = new_ws.to_str().unwrap().to_string();
        h.app.run("workspace.save_as", json!({"path": ws, "new_path": new_ws})).unwrap();
        let w = h.app.scwks.as_ref().unwrap();
        assert_eq!(w.path.as_deref(), Some(new_ws.as_str()), "the held workspace follows the new file");
        assert!(std::path::Path::new(&new_ws).exists(), "the new manifest was written");
        let mp = w.members[0].path.as_ref().expect("the member has a file");
        assert!(mp.ends_with("part.sc"), "the member still names the same file: {mp}");
        assert!(std::path::Path::new(mp).exists());
        assert!(std::path::Path::new(&ws).exists(), "the old file is left in place");
    }

    /// A Save As that cannot write leaves the old workspace file and the held state in place.
    #[test]
    fn a_failed_save_as_leaves_the_old_workspace_in_place() {
        let mut h = Harness::new();
        let ws = make_workspace(&h, "proj.scwks");
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        let bad_new = h.dir.join("no_such_folder").join("moved.scwks");
        let bad_new = bad_new.to_str().unwrap().to_string();
        assert!(h.app.run("workspace.save_as", json!({"path": ws, "new_path": bad_new})).is_err());
        assert_eq!(h.app.scwks.as_ref().unwrap().path.as_deref(), Some(ws.as_str()));
        assert!(std::path::Path::new(&ws).exists());
        assert!(!std::path::Path::new(&bad_new).exists());
    }

    /// A workspace save is refused when a member design cannot be saved: the manifest is not
    /// written and the member's unsaved work is not lost.
    #[test]
    fn a_workspace_save_is_refused_when_a_member_cannot_be_saved() {
        let mut h = Harness::new();
        let ws = make_workspace(&h, "proj.scwks");
        let part = write_member_design(&h, "part.sc");
        let id = add_member_engine(&ws, "part_studio", "Bracket", Some(&part));
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        OpenWorkspace::open_member(&mut h.app, &id).unwrap();
        h.app.run("solid.box", json!({"length": 2, "width": 2, "height": 2})).unwrap();
        // The member now has unsaved changes but its session is read-only, so it cannot be saved.
        h.app.session.read_only = true;
        assert!(h.app.session.is_dirty(), "the member design has unsaved changes");
        let err = h.app.run("workspace.save", json!({"path": ws})).unwrap_err();
        assert!(err.contains("was not saved"), "the save is refused: {err}");
        assert!(h.app.session.is_dirty(), "the member's unsaved work is not lost");
        assert!(h.app.scwks.is_some(), "the workspace is still held");
    }

    /// Closing a workspace closes its member tabs, forgets the workspace, and leaves other tabs.
    #[test]
    fn closing_a_workspace_closes_member_tabs_and_leaves_others() {
        let mut h = Harness::new();
        let ws = make_workspace(&h, "proj.scwks");
        let part = write_member_design(&h, "part.sc");
        let id = add_member_engine(&ws, "part_studio", "Bracket", Some(&part));
        let other = write_member_design(&h, "other.sc");
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        OpenWorkspace::open_member(&mut h.app, &id).unwrap();
        h.app.run("doc.open", json!({"path": other, "new_tab": true})).unwrap();
        assert!(crate::documents::uses_file(&h.app, &part));
        assert!(crate::documents::uses_file(&h.app, &other));
        h.app.run("workspace.close", json!({})).unwrap();
        assert!(h.app.scwks.is_none(), "the workspace is forgotten");
        assert!(!crate::documents::uses_file(&h.app, &part), "the member tab closed");
        assert!(crate::documents::uses_file(&h.app, &other), "the non-member tab stayed");
    }

    /// Cancelling a workspace close whose member is dirty leaves the workspace and its tabs open.
    #[test]
    fn cancelling_a_workspace_close_with_a_dirty_member_keeps_everything() {
        let mut h = Harness::new();
        let ws = make_workspace(&h, "proj.scwks");
        let part = write_member_design(&h, "part.sc");
        let id = add_member_engine(&ws, "part_studio", "Bracket", Some(&part));
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        OpenWorkspace::open_member(&mut h.app, &id).unwrap();
        h.app.run("solid.box", json!({"length": 1, "width": 1, "height": 1})).unwrap();
        assert!(h.app.session.is_dirty());
        h.app.run("workspace.close", json!({})).unwrap();
        assert!(h.app.scwks.as_ref().unwrap().closing, "the close is under way");
        assert!(h.app.docs.closing.is_some(), "the dirty member is asking");
        crate::documents::answer_prompt(&mut h.app, crate::documents::Answer::Cancel);
        assert!(h.app.scwks.is_some(), "the workspace stays after cancel");
        assert!(!h.app.scwks.as_ref().unwrap().closing, "the close is no longer under way");
        assert!(crate::documents::uses_file(&h.app, &part), "the member's tab stays");
    }

    /// Answering Save to a workspace close saves the dirty member, closes its tab, and forgets the
    /// workspace.
    #[test]
    fn saving_a_dirty_member_from_the_workspace_close_forgets_it() {
        let mut h = Harness::new();
        let ws = make_workspace(&h, "proj.scwks");
        let part = write_member_design(&h, "part.sc");
        let id = add_member_engine(&ws, "part_studio", "Bracket", Some(&part));
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        OpenWorkspace::open_member(&mut h.app, &id).unwrap();
        h.app.run("solid.box", json!({"length": 1, "width": 1, "height": 1})).unwrap();
        assert!(h.app.session.is_dirty());
        h.app.run("workspace.close", json!({})).unwrap();
        assert!(h.app.docs.closing.is_some());
        crate::documents::answer_prompt(&mut h.app, crate::documents::Answer::Save);
        crate::save_job::tick(&mut h.app, true);
        crate::documents::saved_for_close(&mut h.app);
        assert!(h.app.scwks.is_none(), "the workspace is forgotten after the save");
        assert!(!crate::documents::uses_file(&h.app, &part), "the member's tab closed");
    }

    /// The `.scwks` files in the harness folder: what a never-saved workspace must never create.
    fn scwks_files(h: &Harness) -> Vec<String> {
        std::fs::read_dir(&h.dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "scwks"))
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect()
    }

    /// `workspace.new` without a path holds the workspace in memory: no file is made, the manifest
    /// is held beside the tabs with a fresh identity and no members, and the tree has its workspace.
    #[test]
    fn a_workspace_new_without_a_path_is_held_in_memory() {
        let mut h = Harness::new();
        let reply = h.app.run("workspace.new", json!({})).unwrap();
        assert!(reply["path"].is_null(), "the engine made no file: {reply}");
        let w = h.app.scwks.as_ref().expect("the workspace is held");
        assert!(w.path.is_none(), "the workspace has no file");
        assert!(!w.id.is_empty(), "the workspace has a fresh identity");
        assert!(!w.name.is_empty(), "the workspace has the engine's name");
        assert!(w.members.is_empty() && w.active.is_none() && w.missing.is_empty());
        assert!(w.dirty, "the workspace is marked unsaved");
        assert!(!w.close_pending && !w.closing);
        assert!(scwks_files(&h).is_empty(), "no manifest file was created");
    }

    /// A workspace that has never been saved is dirty from the start: there is no file to write to,
    /// so closing it asks, and every held change keeps it dirty until the first Save.
    #[test]
    fn a_never_saved_workspace_starts_dirty() {
        let mut h = Harness::new();
        h.app.run("workspace.new", json!({})).unwrap();
        let w = h.app.scwks.as_ref().expect("the workspace is held");
        assert!(w.dirty, "the manifest has never been written");
        assert!(w.is_dirty(&h.app), "the workspace asks before it goes");
    }

    /// Member operations on a never-saved workspace edit the held manifest alone: added, reordered,
    /// renamed and removed members follow the record's own rules, nothing is written to disk, and
    /// the workspace stays dirty throughout.
    #[test]
    fn member_operations_edit_a_never_saved_workspace_in_memory() {
        let mut h = Harness::new();
        h.app.run("workspace.new", json!({})).unwrap();
        h.app.run("workspace.add_member", json!({"kind": "part_studio", "name": "One"})).unwrap();
        h.app.run("workspace.add_member", json!({"kind": "part_studio", "name": "Two"})).unwrap();
        assert_eq!(held_names(&h), vec!["One".to_string(), "Two".to_string()]);
        let (id1, id2) = {
            let w = h.app.scwks.as_ref().unwrap();
            (w.members[0].id.clone(), w.members[1].id.clone())
        };
        // Reorder: Two moves before One, by the rule the engine's command follows.
        h.app.run("workspace.reorder_member", json!({"id": id2, "before": id1})).unwrap();
        assert_eq!(held_names(&h), vec!["Two".to_string(), "One".to_string()]);
        // Rename: a manifest-only change, as it is once saved.
        h.app.run("workspace.rename_member", json!({"id": id2, "name": "Deux"})).unwrap();
        assert_eq!(held_names(&h), vec!["Deux".to_string(), "One".to_string()]);
        // Remove: the member leaves the held manifest.
        h.app.run("workspace.remove_member", json!({"id": id1})).unwrap();
        assert_eq!(held_names(&h), vec!["Deux".to_string()]);
        let w = h.app.scwks.as_ref().unwrap();
        assert!(w.path.is_none() && w.dirty, "still unsaved after every operation");
        assert!(scwks_files(&h).is_empty(), "no member operation wrote a manifest");
    }

    /// The active member follows held changes while unsaved: it is set by id, and leaving the
    /// workspace clears it, as the engine's command does.
    #[test]
    fn the_active_member_follows_held_changes_while_unsaved() {
        let mut h = Harness::new();
        h.app.run("workspace.new", json!({})).unwrap();
        h.app.run("workspace.add_member", json!({"kind": "part_studio", "name": "One"})).unwrap();
        h.app.run("workspace.add_member", json!({"kind": "part_studio", "name": "Two"})).unwrap();
        let id2 = h.app.scwks.as_ref().unwrap().members[1].id.clone();
        h.app.run("workspace.set_active", json!({"id": id2})).unwrap();
        assert_eq!(h.app.scwks.as_ref().unwrap().active.as_deref(), Some(id2.as_str()));
        h.app.run("workspace.remove_member", json!({"id": id2})).unwrap();
        assert!(h.app.scwks.as_ref().unwrap().active.is_none(), "the active member leaving clears it");
    }

    /// The first Save writes the manifest to a new path and backs the workspace with it: the held
    /// workspace takes the path, stops being dirty, its members are made whole against the chosen
    /// folder, and the file on disk holds the workspace as any workspace file does.
    #[test]
    fn first_save_writes_the_manifest_and_backs_the_workspace() {
        let mut h = Harness::new();
        h.app.run("workspace.new", json!({"name": "Fresh"})).unwrap();
        let part = write_member_design(&h, "part.sc");
        h.app.run("workspace.add_member", json!({"kind": "part_studio", "name": "Bracket", "file": part})).unwrap();
        let dest = h.dir.join("fresh.scwks");
        let dest = dest.to_str().unwrap().to_string();
        let reply = h.app.run("workspace.save", json!({"path": dest})).unwrap();
        assert_eq!(reply["saved"], json!(true));
        assert_eq!(reply["path"], json!(dest));
        assert!(std::path::Path::new(&dest).exists(), "the manifest was written");
        let w = h.app.scwks.as_ref().unwrap();
        assert_eq!(w.path.as_deref(), Some(dest.as_str()), "the workspace took its backing path");
        assert!(!w.dirty, "the manifest is written");
        assert!(!w.close_pending);
        let mp = w.members[0].path.as_ref().expect("the member has a file");
        assert!(mp.ends_with("part.sc"), "the member names the design: {mp}");
        assert!(std::path::Path::new(mp).exists(), "the member's file is there");
        let mut s = solidcraft_engine::Session::default();
        let listed = s.execute("workspace.list", &json!({"path": dest})).unwrap();
        assert_eq!(listed["name"], json!("Fresh"));
        assert_eq!(listed["members"].as_array().unwrap().len(), 1, "the file holds the member");
    }

    /// Cancelling the first Save's picker leaves the workspace unsaved and open with its members
    /// and tabs as they were: nothing is written and nothing is lost.
    #[test]
    fn cancelling_the_first_save_picker_leaves_the_workspace_unsaved() {
        let mut h = Harness::new();
        h.app.run("workspace.new", json!({})).unwrap();
        h.app.run("workspace.add_member", json!({"kind": "part_studio", "name": "One"})).unwrap();
        // The picker answers a cancel, as a person who changes their mind does.
        h.app.services.pick_save = Some(Box::new(|_, _| Box::pin(std::future::ready(None))));
        let reply = h.app.run("workspace.save", json!({})).unwrap();
        assert_eq!(reply["saving"], json!(true), "the picker was asked for a place");
        crate::file_picker::tick(&mut h.app, &h.ctx);
        let w = h.app.scwks.as_ref().expect("the workspace stays open");
        assert!(w.path.is_none() && w.dirty, "the workspace is still unsaved");
        assert!(!w.close_pending);
        assert_eq!(held_names(&h), vec!["One".to_string()], "the members are as they were");
        assert!(scwks_files(&h).is_empty(), "no file was written");
    }

    /// A first Save that cannot write leaves the workspace unsaved and open: the failure is the
    /// command's, and no half-written manifest is left behind.
    #[test]
    fn a_first_save_that_cannot_write_leaves_the_workspace_unsaved() {
        let mut h = Harness::new();
        h.app.run("workspace.new", json!({"name": "Fresh"})).unwrap();
        let bad = h.dir.join("no_such_folder").join("fresh.scwks");
        let bad = bad.to_str().unwrap().to_string();
        let err = h.app.run("workspace.save", json!({"path": bad})).unwrap_err();
        assert!(err.contains("no_such_folder"), "the failure names the place: {err}");
        let w = h.app.scwks.as_ref().unwrap();
        assert!(w.path.is_none() && w.dirty, "the workspace is still unsaved");
        assert!(!std::path::Path::new(&bad).exists(), "nothing was written");
    }

    /// The first Save refuses a destination that already holds a file, rather than replacing it:
    /// moving onto one that exists is Save As's business.
    #[test]
    fn first_save_refuses_a_destination_that_already_exists() {
        let mut h = Harness::new();
        h.app.run("workspace.new", json!({"name": "Fresh"})).unwrap();
        let dest = h.dir.join("taken.scwks");
        std::fs::write(&dest, b"another workspace").unwrap();
        let err = h.app.run("workspace.save", json!({"path": dest.to_str().unwrap()})).unwrap_err();
        assert!(err.contains("already"), "the collision is refused: {err}");
        let w = h.app.scwks.as_ref().unwrap();
        assert!(w.path.is_none() && w.dirty, "the workspace is still unsaved");
        assert_eq!(std::fs::read(&dest).unwrap(), b"another workspace", "the file is untouched");
    }

    /// After the first Save the workspace lives the file-backed life: member operations run through
    /// the engine's commands against its file, which write the manifest at once.
    #[test]
    fn after_the_first_save_member_operations_run_through_the_engine() {
        let mut h = Harness::new();
        h.app.run("workspace.new", json!({"name": "Fresh"})).unwrap();
        let part = write_member_design(&h, "part.sc");
        h.app.run("workspace.add_member", json!({"kind": "part_studio", "name": "One", "file": part})).unwrap();
        let dest = h.dir.join("fresh.scwks");
        let dest = dest.to_str().unwrap().to_string();
        h.app.run("workspace.save", json!({"path": dest})).unwrap();
        let two = write_member_design(&h, "two.sc");
        h.app.run("workspace.add_member", json!({"kind": "part_studio", "name": "Two", "file": two})).unwrap();
        assert_eq!(held_names(&h), vec!["One".to_string(), "Two".to_string()]);
        assert!(!h.app.scwks.as_ref().unwrap().dirty, "the engine wrote the manifest at once");
        let mut s = solidcraft_engine::Session::default();
        let listed = s.execute("workspace.list", &json!({"path": dest})).unwrap();
        assert_eq!(listed["members"].as_array().unwrap().len(), 2, "the file holds both members");
    }

    /// An ordinary Save of a backed workspace runs through the engine: the member designs are
    /// saved and the manifest rewritten, and the workspace stays clean.
    #[test]
    fn saving_a_backed_workspace_writes_through_the_engine() {
        let mut h = Harness::new();
        h.app.run("workspace.new", json!({"name": "Fresh"})).unwrap();
        let part = write_member_design(&h, "part.sc");
        h.app.run("workspace.add_member", json!({"kind": "part_studio", "name": "One", "file": part})).unwrap();
        let dest = h.dir.join("fresh.scwks");
        let dest = dest.to_str().unwrap().to_string();
        h.app.run("workspace.save", json!({"path": dest})).unwrap();
        let reply = h.app.run("workspace.save", json!({"path": dest})).unwrap();
        assert_eq!(reply["saved"], json!(true));
        assert_eq!(reply["path"], json!(dest));
        let mut s = solidcraft_engine::Session::default();
        let listed = s.execute("workspace.list", &json!({"path": dest})).unwrap();
        assert_eq!(listed["members"].as_array().unwrap().len(), 1);
        assert!(!h.app.scwks.as_ref().unwrap().dirty);
    }

    /// Save As after the first Save moves the workspace file: the engine rebases the members, the
    /// held workspace follows the new file, and the old one is left in place.
    #[test]
    fn save_as_after_the_first_save_moves_the_workspace_file() {
        let mut h = Harness::new();
        h.app.run("workspace.new", json!({"name": "Fresh"})).unwrap();
        let part = write_member_design(&h, "part.sc");
        h.app.run("workspace.add_member", json!({"kind": "part_studio", "name": "One", "file": part})).unwrap();
        let dest = h.dir.join("fresh.scwks");
        let dest = dest.to_str().unwrap().to_string();
        h.app.run("workspace.save", json!({"path": dest})).unwrap();
        let moved = h.dir.join("moved.scwks");
        let moved = moved.to_str().unwrap().to_string();
        h.app.run("workspace.save_as", json!({"new_path": moved})).unwrap();
        let w = h.app.scwks.as_ref().unwrap();
        assert_eq!(w.path.as_deref(), Some(moved.as_str()), "the held workspace follows the new file");
        assert!(std::path::Path::new(&moved).exists(), "the new manifest was written");
        assert!(std::path::Path::new(&dest).exists(), "the old file is left in place");
        let mp = w.members[0].path.as_ref().expect("the member has a file");
        assert!(mp.ends_with("part.sc") && std::path::Path::new(mp).exists(), "the member still names the same file: {mp}");
    }

    /// Closing a never-saved workspace asks first, and Cancel leaves it and its members exactly as
    /// they were: the question is raised, answered, and nothing is written or lost.
    #[test]
    fn closing_an_unsaved_workspace_asks_and_cancel_keeps_it() {
        let mut h = Harness::new();
        h.app.run("workspace.new", json!({"name": "Fresh"})).unwrap();
        h.app.run("workspace.add_member", json!({"kind": "part_studio", "name": "One"})).unwrap();
        let reply = h.app.run("workspace.close", json!({})).unwrap();
        assert_eq!(reply["close_pending"], json!(true), "the workspace asks before it goes");
        assert!(h.app.scwks.as_ref().unwrap().close_pending);
        assert!(h.app.scwks.is_some(), "the workspace is still held while it asks");
        crate::scwks::answer_workspace_close(&mut h.app, crate::documents::Answer::Cancel);
        assert!(!h.app.scwks.as_ref().unwrap().close_pending, "cancel clears the question");
        assert!(h.app.scwks.is_some(), "cancel leaves the workspace");
        assert_eq!(held_names(&h), vec!["One".to_string()], "the members are as they were");
        assert!(scwks_files(&h).is_empty(), "nothing was written");
    }

    /// Don't Save closes a never-saved workspace without writing: no manifest appears anywhere, and
    /// the member's file on disk stays where it was.
    #[test]
    fn dont_saving_an_unsaved_workspace_closes_it_without_writing() {
        let mut h = Harness::new();
        h.app.run("workspace.new", json!({"name": "Fresh"})).unwrap();
        let part = write_member_design(&h, "part.sc");
        h.app.run("workspace.add_member", json!({"kind": "part_studio", "name": "One", "file": part})).unwrap();
        h.app.run("workspace.close", json!({})).unwrap();
        assert!(h.app.scwks.as_ref().unwrap().close_pending);
        crate::scwks::answer_workspace_close(&mut h.app, crate::documents::Answer::DontSave);
        assert!(h.app.scwks.is_none(), "the workspace is closed");
        assert!(scwks_files(&h).is_empty(), "no manifest was written");
        assert!(std::path::Path::new(&part).exists(), "the member's file stays on disk");
    }

    /// Save from the closing question runs the first-Save flow and closes the workspace only when
    /// the write went through: the manifest is on disk, and the workspace and its tabs are gone.
    #[test]
    fn saving_an_unsaved_workspace_from_its_close_prompt_writes_then_closes() {
        let mut h = Harness::new();
        h.app.run("workspace.new", json!({"name": "Fresh"})).unwrap();
        let part = write_member_design(&h, "part.sc");
        h.app.run("workspace.add_member", json!({"kind": "part_studio", "name": "One", "file": part})).unwrap();
        let dest = h.dir.join("fresh.scwks");
        let picked = dest.to_str().unwrap().to_string();
        h.app.services.pick_save = Some(Box::new(move |_, _| Box::pin(std::future::ready(Some(picked.clone())))));
        h.app.run("workspace.close", json!({})).unwrap();
        assert!(h.app.scwks.as_ref().unwrap().close_pending);
        crate::scwks::answer_workspace_close(&mut h.app, crate::documents::Answer::Save);
        crate::file_picker::tick(&mut h.app, &h.ctx);
        assert!(std::path::Path::new(&dest).exists(), "the first Save wrote the manifest");
        assert!(h.app.scwks.is_none(), "the workspace closed after the write");
        let mut s = solidcraft_engine::Session::default();
        let listed = s.execute("workspace.list", &json!({"path": dest.to_str().unwrap()})).unwrap();
        assert_eq!(listed["members"].as_array().unwrap().len(), 1);
    }

    /// The control channel's `ui.documents {answer}` takes the workspace's closing question while
    /// it stands, the way it takes the tabs'.
    #[test]
    fn the_control_channel_answers_the_workspace_closing_question() {
        let mut h = Harness::new();
        h.app.run("workspace.new", json!({"name": "Fresh"})).unwrap();
        h.app.run("workspace.close", json!({})).unwrap();
        assert!(h.app.scwks.as_ref().unwrap().close_pending);
        crate::documents::control(&mut h.app, &json!({"answer": "cancel"}));
        assert!(!h.app.scwks.as_ref().unwrap().close_pending, "the control channel's cancel clears the question");
        assert!(h.app.scwks.is_some(), "the workspace stays");
    }

    /// A workspace saved on a file closes without the workspace's question: it has nothing unsaved
    /// to ask about, and its member tabs take the ordinary close prompts (regression: the M3
    /// path-backed close flow is unchanged by the never-saved lifecycle).
    #[test]
    fn closing_a_saved_workspace_does_not_ask_the_workspace_question() {
        let mut h = Harness::new();
        let ws = make_workspace(&h, "proj.scwks");
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        let reply = h.app.run("workspace.close", json!({})).unwrap();
        assert_eq!(reply["closed"], json!(true), "a saved workspace closes without asking");
        assert!(h.app.scwks.is_none(), "the workspace is forgotten");
    }

    // -----------------------------------------------------------------------------------------
    // The tree panel's interactions, driven through the real UI: the panel renders, the row is
    // right-clicked where it is drawn, the menu's items are clicked by their handles, and the
    // workspace's own state answers.
    // -----------------------------------------------------------------------------------------

    /// A workspace file with two members whose designs are both on disk, the first the active one.
    /// Returns the workspace path, the two member ids, and the two design paths.
    fn write_two_present(h: &Harness) -> (String, String, String, String, String) {
        let ws = h.dir.join("two.scwks");
        let ws = ws.to_str().unwrap().to_string();
        let one = write_member_design(h, "one.sc");
        let two = write_member_design(h, "two.sc");
        let mut s = solidcraft_engine::Session::default();
        s.execute("workspace.new", &json!({"name": "Two members", "path": ws})).unwrap();
        let id1 = s.execute("workspace.add_member", &json!({"path": ws, "kind": "part_studio", "name": "One", "file": one})).unwrap()["member"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let id2 = s.execute("workspace.add_member", &json!({"path": ws, "kind": "part_studio", "name": "Two", "file": two})).unwrap()["member"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        s.execute("workspace.set_active", &json!({"path": ws, "id": id1})).unwrap();
        (ws, id1, id2, one, two)
    }

    /// Open the workspace, let the tree panel settle, and right-click the member's row: its menu
    /// stands on that member. The settle waits for the panel section to open and the active member's
    /// design to finish loading, so every row is laid out and interactive before the click.
    fn open_and_right_click(h: &mut Harness, ws: &str, member_id: &str) {
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        h.settle();
        right_click_member(h, member_id);
    }

    /// Right-click the member's row in the open, rendered tree: its menu stands on that member. The
    /// row's handle is keyed by the member, so it still resolves after the tree reorders. Any menu
    /// left open by an earlier step is closed first, so this right-click stands on its own.
    fn right_click_member(h: &mut Harness, member_id: &str) {
        crate::context_menu::close(&mut h.app);
        let handle = format!("workspace:member:{member_id}");
        assert!(crate::scenario::handle_at(&handle).is_some(), "the member's row is drawn");
        h.step(&json!({"click": {"handle": handle}, "button": "right"})).unwrap();
        h.frames(3);
    }

    /// The open menu's items as describe reports them, by id.
    fn menu_items(h: &Harness) -> Vec<(String, bool)> {
        crate::context_menu::describe(&h.app)["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|item| Some((item["id"].as_str()?.to_string(), item["enabled"].as_bool()?)))
            .collect()
    }

    /// Right-clicking a member's row opens its menu on that member, with every action drawn and a
    /// handle to click it; the edge items are off where the move would change nothing, and the
    /// active member cannot be made active again.
    #[test]
    fn right_clicking_a_member_row_offers_its_menu() {
        let mut h = Harness::new();
        let (ws, id1, id2, _one, _two) = write_two_present(&h);
        // The second member: not active, between its group's ends.
        open_and_right_click(&mut h, &ws, &id2);
        assert_eq!(h.app.menu.target, crate::context_menu::Target::WorkspaceMember { id: id2.clone() });
        for item in [
            "ui.workspaceMemberOpen",
            "ui.workspaceMemberSetActive",
            "ui.workspaceMemberRename",
            "ui.workspaceMemberMoveUp",
            "ui.workspaceMemberMoveDown",
            "ui.workspaceMemberRemove",
        ] {
            assert!(crate::scenario::handle_at(&format!("menu:{item}")).is_some(), "{item} is drawn");
        }
        let items = menu_items(&h);
        let enabled = |id: &str| items.iter().find(|(item, _)| item == id).map(|(_, on)| *on);
        assert_eq!(enabled("ui.workspaceMemberSetActive"), Some(true), "a member that is not active can be made active");
        assert_eq!(enabled("ui.workspaceMemberMoveUp"), Some(true), "One precedes Two in their group");
        assert_eq!(enabled("ui.workspaceMemberMoveDown"), Some(false), "Two is the last of its group");
        // The first member: active, at its group's top.
        open_and_right_click(&mut h, &ws, &id1);
        let items = menu_items(&h);
        let enabled = |id: &str| items.iter().find(|(item, _)| item == id).map(|(_, on)| *on);
        assert_eq!(enabled("ui.workspaceMemberSetActive"), Some(false), "the active member is already active");
        assert_eq!(enabled("ui.workspaceMemberMoveUp"), Some(false), "One is the first of its group");
        assert_eq!(enabled("ui.workspaceMemberMoveDown"), Some(true), "Two follows One");
    }

    /// The menu's Open runs the member's own open: its design opens in a tab and becomes the active
    /// member.
    #[test]
    fn the_member_menu_opens_the_member() {
        let mut h = Harness::new();
        let (ws, _id1, id2, _one, two) = write_two_present(&h);
        open_and_right_click(&mut h, &ws, &id2);
        h.step(&json!({"click": {"handle": "menu:ui.workspaceMemberOpen"}})).unwrap();
        h.frames(3);
        assert!(crate::documents::uses_file(&h.app, &two), "the member's design opened in a tab");
        assert_eq!(h.app.scwks.as_ref().unwrap().active.as_deref(), Some(id2.as_str()), "the opened member is the active one");
    }

    /// The menu's Set Active marks the member active without switching the shown design: it is the
    /// member the workspace saves as shown last, not a tab change.
    #[test]
    fn the_member_menu_sets_the_active_member() {
        let mut h = Harness::new();
        let (ws, _id1, id2, one, _two) = write_two_present(&h);
        open_and_right_click(&mut h, &ws, &id2);
        h.step(&json!({"click": {"handle": "menu:ui.workspaceMemberSetActive"}})).unwrap();
        h.frames(3);
        assert_eq!(h.app.scwks.as_ref().unwrap().active.as_deref(), Some(id2.as_str()), "the member is marked active");
        assert!(crate::documents::uses_file(&h.app, &one), "Set Active does not switch the shown design");
    }

    /// The menu's Rename opens the rename box with the member's name, and committing renames the
    /// member in the manifest only: the design's own name and its file are untouched (§4.4).
    #[test]
    fn the_member_menu_renames_through_the_rename_box() {
        let mut h = Harness::new();
        let (ws, _id1, id2, _one, two) = write_two_present(&h);
        open_and_right_click(&mut h, &ws, &id2);
        h.step(&json!({"click": {"handle": "menu:ui.workspaceMemberRename"}})).unwrap();
        h.frames(3);
        let rename = h.app.menu.rename.as_ref().expect("the rename box stands");
        assert_eq!(rename.text, "Two", "the box opens with the member's name");
        h.call("ui.rename", json!({"text": "Deux", "commit": true}));
        h.frames(2);
        assert_eq!(held_names(&h), vec!["One".to_string(), "Deux".to_string()]);
        assert!(h.app.menu.rename.is_none(), "a committed rename closes the box");
        // The manifest file holds the new name; the design's file is untouched.
        let mut s = solidcraft_engine::Session::default();
        let listed = s.execute("workspace.list", &json!({"path": ws})).unwrap();
        assert_eq!(listed["members"][1]["name"], json!("Deux"));
        assert!(std::path::Path::new(&two).exists());
    }

    /// A refused name keeps the rename box open, and the member keeps its name: the refusal is the
    /// workspace's own rule, reported as every rename's is.
    #[test]
    fn a_refused_member_rename_keeps_the_box_open() {
        let mut h = Harness::new();
        let (ws, _id1, id2, _one, _two) = write_two_present(&h);
        open_and_right_click(&mut h, &ws, &id2);
        h.step(&json!({"click": {"handle": "menu:ui.workspaceMemberRename"}})).unwrap();
        h.frames(3);
        let long = "x".repeat(300);
        let reply = h.call("ui.rename", json!({"text": long, "commit": true}));
        assert!(reply.get("error").is_some(), "the too-long name is refused: {reply}");
        assert!(h.app.menu.rename.is_some(), "the box stays open on a refusal");
        assert_eq!(held_names(&h), vec!["One".to_string(), "Two".to_string()], "the member keeps its name");
    }

    /// A member's rename survives a tab switch: it is keyed by the member, not by the design shown
    /// (the workspace stays open while the question is answered).
    #[test]
    fn a_member_rename_survives_a_tab_switch() {
        let mut h = Harness::new();
        let (ws, _id1, id2, _one, _two) = write_two_present(&h);
        let other = write_member_design(&h, "other.sc");
        open_and_right_click(&mut h, &ws, &id2);
        h.step(&json!({"click": {"handle": "menu:ui.workspaceMemberRename"}})).unwrap();
        h.frames(3);
        // Another design is shown meanwhile: the shown design changes under the open box.
        h.app.run("doc.open", json!({"path": other, "new_tab": true})).unwrap();
        h.frames(2);
        h.call("ui.rename", json!({"text": "Deux", "commit": true}));
        assert_eq!(held_names(&h), vec!["One".to_string(), "Deux".to_string()], "the member's rename went through");
    }

    /// The menu's Remove asks before the member leaves: the question stands over the workspace, and
    /// answering it removes the member from the manifest while its design file stays on disk (§4.5).
    #[test]
    fn the_member_menu_removes_after_confirmation() {
        let mut h = Harness::new();
        let (ws, _id1, id2, _one, two) = write_two_present(&h);
        open_and_right_click(&mut h, &ws, &id2);
        h.step(&json!({"click": {"handle": "menu:ui.workspaceMemberRemove"}})).unwrap();
        h.frames(3);
        assert_eq!(h.app.scwks.as_ref().unwrap().remove_pending.as_deref(), Some(id2.as_str()), "the question stands");
        h.step(&json!({"click": {"handle": "dialog:ok"}})).unwrap();
        h.frames(3);
        assert!(h.app.scwks.as_ref().unwrap().remove_pending.is_none(), "the answer clears the question");
        assert_eq!(held_names(&h), vec!["One".to_string()], "the member left the workspace");
        assert!(std::path::Path::new(&two).exists(), "removal never deletes the file");
        let mut s = solidcraft_engine::Session::default();
        let listed = s.execute("workspace.list", &json!({"path": ws})).unwrap();
        assert_eq!(listed["members"].as_array().unwrap().len(), 1, "the manifest file holds one member");
    }

    /// Cancelling the removal question changes nothing: the member stays in the workspace and the
    /// manifest file is untouched.
    #[test]
    fn cancelling_the_member_removal_changes_nothing() {
        let mut h = Harness::new();
        let (ws, _id1, id2, _one, _two) = write_two_present(&h);
        open_and_right_click(&mut h, &ws, &id2);
        h.step(&json!({"click": {"handle": "menu:ui.workspaceMemberRemove"}})).unwrap();
        h.frames(3);
        assert!(h.app.scwks.as_ref().unwrap().remove_pending.is_some());
        h.step(&json!({"click": {"handle": "dialog:cancel"}})).unwrap();
        h.frames(3);
        assert!(h.app.scwks.as_ref().unwrap().remove_pending.is_none(), "cancel clears the question");
        assert_eq!(held_names(&h), vec!["One".to_string(), "Two".to_string()], "the member stays");
        let mut s = solidcraft_engine::Session::default();
        let listed = s.execute("workspace.list", &json!({"path": ws})).unwrap();
        assert_eq!(listed["members"].as_array().unwrap().len(), 2, "the manifest file is untouched");
    }

    /// The panel header's add button opens the add-member menu: a new design of either kind, or an
    /// existing design file.
    #[test]
    fn the_add_button_offers_the_add_menu() {
        let mut h = Harness::new();
        let (ws, _id1, _id2, _one, _two) = write_two_present(&h);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        h.frames(5);
        assert!(crate::scenario::handle_at("workspace:add-member").is_some(), "the header's add button is drawn");
        h.step(&json!({"click": {"handle": "workspace:add-member"}})).unwrap();
        h.frames(3);
        assert_eq!(h.app.menu.target, crate::context_menu::Target::WorkspaceAdd);
        for item in ["ui.workspaceNewPartStudio", "ui.workspaceNewAssembly", "ui.workspaceAddExisting"] {
            assert!(crate::scenario::handle_at(&format!("menu:{item}")).is_some(), "{item} is drawn");
        }
    }

    /// "New Part Studio" adds a member named after its kind and numbered, creating the design file
    /// beside the workspace and opening it; the numbering counts the members of its kind alone.
    #[test]
    fn the_add_menu_creates_members_numbered_after_their_kind() {
        let mut h = Harness::new();
        let ws = make_workspace(&h, "proj.scwks");
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        h.frames(5);
        let add = |h: &mut Harness, item: &str| {
            h.step(&json!({"click": {"handle": "workspace:add-member"}})).unwrap();
            h.frames(3);
            h.step(&json!({"click": {"handle": format!("menu:{item}")}})).unwrap();
            h.settle();
        };
        add(&mut h, "ui.workspaceNewPartStudio");
        add(&mut h, "ui.workspaceNewAssembly");
        add(&mut h, "ui.workspaceNewPartStudio");
        assert_eq!(
            held_names(&h),
            vec!["Part Studio 1".to_string(), "Assembly 1".to_string(), "Part Studio 2".to_string()],
            "each kind is numbered after its own members"
        );
        let members = h.app.scwks.as_ref().unwrap().members.clone();
        assert!(members[0].path.as_deref().is_some_and(|p| p.ends_with("proj-Part Studio 1.sc") && std::path::Path::new(p).exists()));
        assert!(members[1].path.as_deref().is_some_and(|p| p.ends_with("proj-Assembly 1.scasm") && std::path::Path::new(p).exists()));
        assert!(crate::documents::uses_file(&h.app, members[2].path.as_ref().expect("the new member has a file")), "the new design opened");
    }

    /// "New Part Studio" on a workspace that has never been saved is held in memory: the member is
    /// recorded with a blank design tab, and no file appears anywhere (the M4-B/C lifecycle).
    #[test]
    fn the_add_menu_on_an_unsaved_workspace_writes_nothing() {
        let mut h = Harness::new();
        h.app.run("workspace.new", json!({})).unwrap();
        h.frames(5);
        h.step(&json!({"click": {"handle": "workspace:add-member"}})).unwrap();
        h.frames(3);
        h.step(&json!({"click": {"handle": "menu:ui.workspaceNewPartStudio"}})).unwrap();
        h.settle();
        assert_eq!(held_names(&h), vec!["Part Studio 1".to_string()]);
        let w = h.app.scwks.as_ref().unwrap();
        assert!(w.path.is_none() && w.dirty, "the workspace is still unsaved");
        assert!(w.members[0].path.is_none(), "the member has no file yet");
        assert!(scwks_files(&h).is_empty(), "no manifest file was written");
    }

    /// "Add Existing Design…" records the picked file as a member named after its stem, of the kind
    /// its extension says; cancelling the picker adds nothing.
    #[test]
    fn the_add_menu_adds_an_existing_design() {
        let mut h = Harness::new();
        let ws = make_workspace(&h, "proj.scwks");
        // A drawing file held as raw bytes: adding it records the member, and this test never opens
        // the drawing, so its bytes need not be a design.
        std::fs::write(h.dir.join("sheet.scdwg"), b"a drawing file, added to the workspace").unwrap();
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        h.frames(5);
        // The picker answers with the file the scenario chose.
        h.step(&json!({"choose_file": "sheet.scdwg"})).unwrap();
        h.step(&json!({"click": {"handle": "workspace:add-member"}})).unwrap();
        h.frames(3);
        h.step(&json!({"click": {"handle": "menu:ui.workspaceAddExisting"}})).unwrap();
        h.settle();
        assert_eq!(held_names(&h), vec!["sheet".to_string()], "the member is named after the file's stem");
        let member = h.app.scwks.as_ref().unwrap().members[0].clone();
        assert_eq!(member.kind, "drawing", "the kind is the extension's");
        assert!(member.exists, "the picked file is on disk");
        // Cancelling the picker adds nothing, as it does a Save.
        let ws2 = make_workspace(&h, "empty.scwks");
        h.app.run("workspace.close", json!({})).unwrap();
        h.app.run("workspace.open", json!({"path": ws2})).unwrap();
        h.frames(5);
        h.step(&json!({"click": {"handle": "workspace:add-member"}})).unwrap();
        h.frames(3);
        h.step(&json!({"click": {"handle": "menu:ui.workspaceAddExisting"}})).unwrap();
        h.settle();
        assert!(held_names(&h).is_empty(), "a cancelled picker adds no member");
    }

    /// Move up and Move down reorder within the member's kind group: the manifest's order follows
    /// the move, the active member is untouched, and the tree shows the new order at once.
    #[test]
    fn the_member_menu_moves_within_the_kind_group() {
        let mut h = Harness::new();
        let ws = h.dir.join("three.scwks");
        let ws = ws.to_str().unwrap().to_string();
        let one = write_member_design(&h, "one.sc");
        let two = write_member_design(&h, "two.sc");
        // A drawing member joins as a file of its own; its bytes need not be a design, as the
        // drawing is never opened here (the active member is a part studio).
        let sheet = h.dir.join("sheet.scdwg");
        std::fs::write(&sheet, b"a drawing file, held by the workspace").unwrap();
        let sheet = sheet.to_str().unwrap().to_string();
        let mut s = solidcraft_engine::Session::default();
        s.execute("workspace.new", &json!({"name": "Three members", "path": ws})).unwrap();
        let id1 = s.execute("workspace.add_member", &json!({"path": ws, "kind": "part_studio", "name": "One", "file": one})).unwrap()["member"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let id2 = s.execute("workspace.add_member", &json!({"path": ws, "kind": "part_studio", "name": "Two", "file": two})).unwrap()["member"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        s.execute("workspace.add_member", &json!({"path": ws, "kind": "drawing", "name": "Sheet", "file": sheet})).unwrap();
        s.execute("workspace.set_active", &json!({"path": ws, "id": id1})).unwrap();
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        h.frames(5);
        assert_eq!(held_names(&h), vec!["One".to_string(), "Two".to_string(), "Sheet".to_string()]);
        // One moves down: the next part studio after One is Two, and the member that follows Two is
        // the drawing, so One lands between Two and the drawing.
        right_click_member(&mut h, &id1);
        h.step(&json!({"click": {"handle": "menu:ui.workspaceMemberMoveDown"}})).unwrap();
        h.settle();
        assert_eq!(held_names(&h), vec!["Two".to_string(), "One".to_string(), "Sheet".to_string()], "One moved below Two");
        assert_eq!(h.app.scwks.as_ref().unwrap().active.as_deref(), Some(id1.as_str()), "the active member is untouched");
        // One moves back up: before the member of its kind that precedes it.
        right_click_member(&mut h, &id1);
        h.step(&json!({"click": {"handle": "menu:ui.workspaceMemberMoveUp"}})).unwrap();
        h.settle();
        assert_eq!(held_names(&h), vec!["One".to_string(), "Two".to_string(), "Sheet".to_string()], "One moved back above Two");
        // Two is the last part studio: nothing of its kind follows, so it cannot move down.
        right_click_member(&mut h, &id2);
        let items = menu_items(&h);
        assert_eq!(items.iter().find(|(id, _)| id == "ui.workspaceMemberMoveDown").map(|(_, on)| *on), Some(false));
    }

    /// Clicking a member's row opens its design, as the tree has always done: the row's left click
    /// runs the same open-and-switch machinery the tabs use.
    #[test]
    fn clicking_a_member_row_opens_its_design() {
        let mut h = Harness::new();
        let (ws, _id1, id2, _one, two) = write_two_present(&h);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        h.settle();
        h.step(&json!({"click": {"handle": format!("workspace:member:{id2}")}})).unwrap();
        h.settle();
        assert!(crate::documents::uses_file(&h.app, &two), "the member's design opened");
        assert_eq!(h.app.scwks.as_ref().unwrap().active.as_deref(), Some(id2.as_str()), "the opened member is the active one");
    }

    /// One write a browser workspace save handed to host storage: the path, the bytes, and the channel
    /// the browser's storage worker would answer on. A test answers it to stand in for the write
    /// landing (`Ok`) or failing (`Err`).
    type HostWrite = (String, Vec<u8>, std::sync::mpsc::Sender<Result<(), String>>);

    /// The browser host stand-in: its presence switches the save flow to the browser's, the way the
    /// web app's service does. Each write is recorded — path, bytes and the answer channel — and the
    /// tests answer the writes themselves through each [`HostWrite`]'s channel, which is how the
    /// acknowledgement a real browser storage worker sends is exercised rather than bypassed. It writes
    /// nothing to disk on purpose: a browser's storage is not the file system the native
    /// changed-on-disk check watches, so a stand-in that wrote member files would make the next save
    /// refuse them as changed on disk. What a save made durable is read back by answering its writes;
    /// the lifecycle test puts a finished manifest on disk itself to reopen from.
    fn browser_host(h: &mut Harness) -> std::rc::Rc<std::cell::RefCell<Vec<HostWrite>>> {
        let writes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let pending = writes.clone();
        h.app.services.persist_design = Some(Box::new(move |path, bytes| {
            let (send, receive) = std::sync::mpsc::channel();
            pending.borrow_mut().push((path, bytes, send));
            receive
        }));
        writes
    }

    /// The browser host stand-in for creating one new file: its presence switches the new-member flow
    /// to the browser's deferred, exclusive create. Each creation is recorded — path, bytes and the
    /// answer channel — and the tests answer the creations themselves through each channel, which is
    /// how the refusal of a file storage already holds, and the recording of a member once its file is
    /// durable, are told apart from the synchronous path.
    fn browser_create_host(h: &mut Harness) -> std::rc::Rc<std::cell::RefCell<Vec<HostWrite>>> {
        let creations = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let pending = creations.clone();
        h.app.services.create_new_file = Some(Box::new(move |path, bytes| {
            let (send, receive) = std::sync::mpsc::channel();
            pending.borrow_mut().push((path, bytes, send));
            receive
        }));
        creations
    }

    /// The file a new member gets is made deterministically: the workspace's stem, the member's name
    /// made safe for a file name, and the kind's extension — and two members of one workspace never
    /// share a file.
    #[test]
    fn a_new_member_file_is_made_from_the_workspace_and_member_names() {
        let h = Harness::new();
        let ws = h.dir.join("proj.scwks");
        let ws = ws.to_str().unwrap().to_string();
        let bracket = super::derive_member_path(&ws, "Bracket", "sc").unwrap();
        let plate = super::derive_member_path(&ws, "Plate", "sc").unwrap();
        assert_eq!(bracket, h.dir.join("proj-Bracket.sc").to_string_lossy());
        assert_eq!(plate, h.dir.join("proj-Plate.sc").to_string_lossy());
        assert_ne!(bracket, plate, "two members never share a file");
        let drawn = super::derive_member_path(&ws, "Sheet 1", "scdwgt").unwrap();
        assert!(drawn.ends_with("proj-Sheet 1.scdwgt"), "{drawn}");
    }

    /// A member name a file name cannot hold is made safe before it becomes a file name.
    #[test]
    fn a_member_name_is_made_safe_for_a_file_name() {
        let h = Harness::new();
        let ws = h.dir.join("proj.scwks");
        let ws = ws.to_str().unwrap().to_string();
        let path = super::derive_member_path(&ws, "Br/ack:et*x", "sc").unwrap();
        assert!(path.ends_with("proj-Bracketx.sc"), "{path}");
    }

    /// A file already at the derived path is refused, so creating a member never overwrites a file —
    /// asked of the storage in use, as the browser's own files answer like the disk's.
    #[test]
    fn a_new_member_is_refused_when_its_file_is_already_there() {
        let h = Harness::new();
        let ws = h.dir.join("proj.scwks");
        let ws = ws.to_str().unwrap().to_string();
        let taken = h.dir.join("proj-Bracket.sc");
        std::fs::write(&taken, b"another design").unwrap();
        let err = super::derive_member_path(&ws, "Bracket", "sc").unwrap_err();
        assert!(err.contains("already"), "{err}");
        assert_eq!(std::fs::read(&taken).unwrap(), b"another design", "the file is untouched");
    }

    /// A workspace the browser keeps on the computer's disk is one file handle: it is told apart
    /// from the browser's own files and from an ordinary disk path, and its refusal names the way out.
    #[test]
    fn a_disk_workspace_is_told_apart_and_its_refusal_names_the_way_out() {
        assert!(super::is_browser_disk_workspace("/disk/abc123/proj.scwks"));
        assert!(!super::is_browser_disk_workspace("/opfs/proj.scwks"));
        assert!(!super::is_browser_disk_workspace("/home/user/proj.scwks"));
        let refusal = super::disk_workspace_member_refusal();
        assert!(refusal.contains("Save As"), "{refusal}");
        assert!(refusal.contains("browser storage"), "{refusal}");
    }

    /// A workspace save in the browser is answered once its writes are durable: the dirty member
    /// design's write is acknowledged first — only then is the member clean — and the manifest's write
    /// is acknowledged last, so the workspace is clean only over a manifest that landed.
    #[test]
    fn a_browser_workspace_save_saves_the_dirty_member_designs() {
        let mut h = Harness::new();
        let writes = browser_host(&mut h);
        let (ws, id1, _id2, one, _two) = write_two_present(&h);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        OpenWorkspace::open_member(&mut h.app, &id1).unwrap();
        let before = std::fs::read(&one).unwrap();
        h.app.run("solid.box", json!({"length": 30, "width": 40, "height": 50})).unwrap();
        assert!(h.app.session.is_dirty(), "the member design holds work");
        assert!(h.app.scwks.as_ref().unwrap().is_dirty(&h.app), "the workspace holds unsaved member work");
        let reply = h.app.run("workspace.save", json!({})).unwrap();
        assert_eq!(reply["saving"], json!(true), "the save is under way, answered once its writes are durable");
        // The member design's write is in flight; the manifest waits for it. Answer the member.
        let (member_path, member_bytes, member_done) = writes.borrow_mut().remove(0);
        assert_eq!(member_path, one, "the member's own file is the one written");
        assert_ne!(member_bytes, before, "the write carries the member's new work");
        member_done.send(Ok(())).unwrap();
        crate::save_job::tick(&mut h.app, false);
        assert!(!h.app.session.is_dirty(), "the member design took its saved state once acknowledged");
        // The manifest's write begins only now that the member is durable; answer it.
        let (manifest_path, manifest_bytes, manifest_done) = writes.borrow_mut().remove(0);
        assert_eq!(manifest_path, ws, "the manifest is written to the workspace's own file");
        assert!(!manifest_bytes.is_empty(), "the manifest carries bytes");
        manifest_done.send(Ok(())).unwrap();
        crate::save_job::tick(&mut h.app, false);
        assert!(!h.app.scwks.as_ref().unwrap().is_dirty(&h.app), "the workspace is clean once its writes are durable");
    }

    /// A browser member whose file the browser's storage already holds is refused — the case where
    /// the session's own files view never learned of the file (one another tab created after startup)
    /// and the exclusive create asks the storage itself: the member is not recorded over the file
    /// that is there, the refusal is reported, and nothing is written.
    #[test]
    fn a_browser_member_whose_file_storage_already_holds_is_refused() {
        let mut h = Harness::new();
        let creations = browser_create_host(&mut h);
        let (ws, _id1, _id2, _one, _two) = write_two_present(&h);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        let members_before = h.app.scwks.as_ref().unwrap().members.len();
        // The session's view holds no such file, so the synchronous derive passes...
        let derived = super::new_member_file_path(&ws, "part_studio", "Bracket").unwrap();
        assert!(!std::path::Path::new(&derived).exists(), "the session's own view holds no such file");
        // ...and the create is under way, answered once the browser's write is.
        let reply = h.app.run("workspace.add_member", json!({"path": ws, "kind": "part_studio", "name": "Bracket"})).unwrap();
        assert_eq!(reply["creating"], json!(true), "the create is under way, answered once its write is");
        let (path, _bytes, done) = creations.borrow_mut().remove(0);
        assert_eq!(path, derived, "the exclusive create is asked for the derived file");
        // The browser's storage holds the file: the create is refused.
        done.send(Err(format!("a file is already there: {derived}"))).unwrap();
        crate::save_job::tick(&mut h.app, false);
        assert_eq!(h.app.scwks.as_ref().unwrap().members.len(), members_before, "the member is not recorded over the file");
        assert!(h.app.status.as_ref().is_some_and(|s| s.2), "the refusal is reported");
        assert!(!std::path::Path::new(&derived).exists(), "the refused create wrote nothing");
    }

    /// A browser member is recorded once the browser's exclusive create lands: the file is in storage,
    /// the write is acknowledged, and the member joins the manifest the way the synchronous create
    /// records it.
    #[test]
    fn a_browser_member_is_recorded_once_its_file_is_created() {
        let mut h = Harness::new();
        let creations = browser_create_host(&mut h);
        let (ws, _id1, _id2, _one, _two) = write_two_present(&h);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        let reply = h.app.run("workspace.add_member", json!({"path": ws, "kind": "part_studio", "name": "Bracket"})).unwrap();
        assert_eq!(reply["creating"], json!(true));
        let (path, bytes, done) = creations.borrow_mut().remove(0);
        // The exclusive create lands: the file is in storage (here, on disk, as the native files view
        // reads it) and the write is acknowledged.
        std::fs::write(&path, &bytes).unwrap();
        done.send(Ok(())).unwrap();
        crate::save_job::tick(&mut h.app, false);
        let members = &h.app.scwks.as_ref().unwrap().members;
        assert!(members.iter().any(|m| m.name == "Bracket"), "the member is recorded once the file is durable");
    }

    /// A browser member create is refused while another is under way: one file operation runs at a
    /// time, and the refused create asks the browser for nothing.
    #[test]
    fn a_browser_member_create_is_refused_while_another_is_under_way() {
        let mut h = Harness::new();
        let creations = browser_create_host(&mut h);
        let (ws, _id1, _id2, _one, _two) = write_two_present(&h);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        // The first create is under way: its answer has not arrived, as a slow browser write does.
        h.app.run("workspace.add_member", json!({"path": ws, "kind": "part_studio", "name": "Bracket"})).unwrap();
        assert!(h.app.member_creating.is_some(), "the first create is under way");
        // A second is refused while the first is in flight.
        let err = h.app.run("workspace.add_member", json!({"path": ws, "kind": "part_studio", "name": "Plate"})).unwrap_err();
        assert!(err.contains("file operation"), "{err}");
        assert_eq!(creations.borrow().len(), 1, "the refused create asked the browser for nothing");
    }

    /// A member whose browser save is already running refuses the workspace save, as the native path
    /// refuses a busy tab: the manifest must not be written while a member's work is in flight.
    #[test]
    fn a_browser_workspace_save_is_refused_while_a_member_is_still_saving() {
        let mut h = Harness::new();
        browser_host(&mut h);
        let (ws, id1, _id2, _one, _two) = write_two_present(&h);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        OpenWorkspace::open_member(&mut h.app, &id1).unwrap();
        h.app.run("solid.box", json!({"length": 10, "width": 10, "height": 10})).unwrap();
        let manifest_before = std::fs::read(&ws).unwrap();
        // The member's own save starts and its answer never arrives, as a slow browser write does.
        assert!(crate::save_job::start(&mut h.app, "file.save", json!({})), "the member's save began");
        let err = h.app.run("workspace.save", json!({})).unwrap_err();
        assert!(err.contains("member"), "{err}");
        assert!(err.contains("busy"), "{err}");
        assert_eq!(std::fs::read(&ws).unwrap(), manifest_before, "the manifest was not rewritten");
    }

    /// A browser workspace save whose member write fails is not a success: the member's work stays
    /// unsaved and retryable, the workspace stays dirty over it, the manifest is never written, and
    /// the failure is reported.
    #[test]
    fn a_browser_workspace_save_whose_member_write_fails_leaves_the_workspace_dirty() {
        let mut h = Harness::new();
        let writes = browser_host(&mut h);
        let (ws, id1, _id2, _one, _two) = write_two_present(&h);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        OpenWorkspace::open_member(&mut h.app, &id1).unwrap();
        let manifest_before = std::fs::read(&ws).unwrap();
        h.app.run("solid.box", json!({"length": 30, "width": 40, "height": 50})).unwrap();
        assert!(h.app.session.is_dirty(), "the member design holds work");
        h.app.run("workspace.save", json!({})).unwrap();
        // The member's write fails: nothing about the save may be taken as durable.
        let (_path, _bytes, done) = writes.borrow_mut().remove(0);
        done.send(Err("permission denied".into())).unwrap();
        crate::save_job::tick(&mut h.app, false);
        assert!(h.app.session.is_dirty(), "the member's work is not durable, so it stays unsaved");
        assert!(h.app.scwks.as_ref().unwrap().is_dirty(&h.app), "the workspace stays dirty over a member that did not save");
        assert!(writes.borrow().is_empty(), "the manifest write never began");
        assert_eq!(std::fs::read(&ws).unwrap(), manifest_before, "the manifest was not written");
        assert!(h.app.status.as_ref().is_some_and(|(_, _, error)| *error), "the failure is reported");
    }

    /// A browser workspace save whose manifest write fails is not reported as saved, even though the
    /// member design's write landed: the member stays durable, the workspace stays open, and the
    /// failure is reported.
    #[test]
    fn a_browser_workspace_save_whose_manifest_write_fails_is_not_reported_as_saved() {
        let mut h = Harness::new();
        let writes = browser_host(&mut h);
        let (ws, id1, _id2, _one, _two) = write_two_present(&h);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        OpenWorkspace::open_member(&mut h.app, &id1).unwrap();
        h.app.run("solid.box", json!({"length": 30, "width": 40, "height": 50})).unwrap();
        h.app.run("workspace.save", json!({})).unwrap();
        // The member's write lands: its work is durable and its tab clean.
        let (_, _, member_done) = writes.borrow_mut().remove(0);
        member_done.send(Ok(())).unwrap();
        crate::save_job::tick(&mut h.app, false);
        assert!(!h.app.session.is_dirty(), "the member design is durable");
        // The manifest's write begins now and fails: the save is not reported as done.
        let (_path, _bytes, manifest_done) = writes.borrow_mut().remove(0);
        manifest_done.send(Err("the manifest could not be written".into())).unwrap();
        crate::save_job::tick(&mut h.app, false);
        assert!(!h.app.session.is_dirty(), "the member that landed stays durable");
        assert!(h.app.scwks.is_some(), "the workspace stays open over a failed manifest write");
        assert!(h.app.status.as_ref().is_some_and(|(_, _, error)| *error), "the failed save is reported");
    }

    /// A browser workspace save retries cleanly after a failed write: the retry, answered successfully,
    /// makes the member clean and the workspace saved.
    #[test]
    fn a_browser_workspace_save_retries_after_a_failed_write() {
        let mut h = Harness::new();
        let writes = browser_host(&mut h);
        let (ws, id1, _id2, _one, _two) = write_two_present(&h);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        OpenWorkspace::open_member(&mut h.app, &id1).unwrap();
        h.app.run("solid.box", json!({"length": 30, "width": 40, "height": 50})).unwrap();
        // The first save's member write fails: the workspace stays dirty and retryable.
        h.app.run("workspace.save", json!({})).unwrap();
        let (_, _, done) = writes.borrow_mut().remove(0);
        done.send(Err("the storage is full".into())).unwrap();
        crate::save_job::tick(&mut h.app, false);
        assert!(h.app.session.is_dirty(), "the failed save leaves the member's work unsaved");
        assert!(h.app.scwks.as_ref().unwrap().is_dirty(&h.app), "the failed save leaves the workspace dirty");
        // The retry: the same member, answered successfully this time, saves the workspace.
        h.app.run("workspace.save", json!({})).unwrap();
        let (_, _bytes, member_done) = writes.borrow_mut().remove(0);
        member_done.send(Ok(())).unwrap();
        crate::save_job::tick(&mut h.app, false);
        let (_path, _bytes, manifest_done) = writes.borrow_mut().remove(0);
        manifest_done.send(Ok(())).unwrap();
        crate::save_job::tick(&mut h.app, false);
        assert!(!h.app.session.is_dirty(), "the member took its saved state on the retry");
        assert!(!h.app.scwks.as_ref().unwrap().is_dirty(&h.app), "the retry saves the workspace");
    }

    /// A browser workspace save of two dirty members is partial when one write fails: the member whose
    /// write landed is durable and clean, the member whose write failed stays dirty, the workspace
    /// stays dirty over it, and the manifest is never written.
    #[test]
    fn a_browser_workspace_save_of_two_members_is_partial_when_one_write_fails() {
        let mut h = Harness::new();
        let writes = browser_host(&mut h);
        let (ws, id1, id2, one, two) = write_two_present(&h);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        OpenWorkspace::open_member(&mut h.app, &id1).unwrap();
        h.app.run("solid.box", json!({"length": 10, "width": 10, "height": 10})).unwrap();
        OpenWorkspace::open_member(&mut h.app, &id2).unwrap();
        h.app.run("solid.box", json!({"length": 20, "width": 20, "height": 20})).unwrap();
        assert!(h.app.session.is_dirty(), "the shown member holds work");
        h.app.run("workspace.save", json!({})).unwrap();
        assert_eq!(writes.borrow().len(), 2, "both dirty members are written");
        // The first member's write fails; the second's lands.
        let (first_path, _bytes, first_done) = writes.borrow_mut().remove(0);
        assert_eq!(first_path, one, "members are written in their held order");
        first_done.send(Err("this member's write failed".into())).unwrap();
        let (second_path, _bytes, second_done) = writes.borrow_mut().remove(0);
        assert_eq!(second_path, two);
        second_done.send(Ok(())).unwrap();
        crate::save_job::tick(&mut h.app, false);
        // The failed member stays dirty and retryable; the landed member is durable and clean.
        let failed = crate::documents::session_at(&h.app, &one).expect("the failed member's tab is open");
        assert!(failed.is_dirty(), "the member whose write failed stays unsaved");
        assert!(!h.app.session.is_dirty(), "the member whose write landed is clean");
        assert!(h.app.scwks.as_ref().unwrap().is_dirty(&h.app), "the workspace stays dirty over the failed member");
        assert!(writes.borrow().is_empty(), "the manifest write never began");
        assert!(h.app.status.as_ref().is_some_and(|(_, _, error)| *error), "the partial failure is reported");
    }

    /// The browser's whole lifecycle: create, add members, first Save, close, reopen — every member
    /// resolves to its file with its name, kind and the active member intact; a changed member saves
    /// and the others stay exactly as they were. Each save is answered once its writes are durable.
    #[test]
    fn the_browser_lifecycle_saves_reopens_and_keeps_members_apart() {
        let mut h = Harness::new();
        let writes = browser_host(&mut h);
        h.app.run("workspace.new", json!({"name": "Life"})).unwrap();
        let bracket_file = write_member_design(&h, "bracket.sc");
        let plate_file = write_member_design(&h, "plate.sc");
        let bracket =
            h.app.run("workspace.add_member", json!({"kind": "part_studio", "name": "Bracket", "file": bracket_file})).unwrap()["member"]["id"]
                .as_str()
                .unwrap()
                .to_string();
        h.app.run("workspace.add_member", json!({"kind": "part_studio", "name": "Plate", "file": plate_file})).unwrap();
        h.app.run("workspace.set_active", json!({"id": bracket})).unwrap();
        let dest = h.dir.join("life.scwks");
        let dest = dest.to_str().unwrap().to_string();
        let reply = h.app.run("workspace.save", json!({"path": dest})).unwrap();
        assert_eq!(reply["saving"], json!(true), "the first Save is under way, answered once durable");
        // The members were only just added, not dirty: the first Save writes the manifest alone, which
        // the tick starts once nothing else is in flight.
        crate::save_job::tick(&mut h.app, false);
        let (manifest_path, manifest_bytes, manifest_done) = writes.borrow_mut().remove(0);
        assert_eq!(manifest_path, dest, "the first Save writes the manifest to its destination");
        manifest_done.send(Ok(())).unwrap();
        crate::save_job::tick(&mut h.app, false);
        assert!(!h.app.scwks.as_ref().unwrap().dirty, "the workspace is clean once the manifest is durable");
        // The stand-in puts nothing on disk; lay the acknowledged manifest down so the reopen reads
        // what the save made durable.
        std::fs::write(&dest, &manifest_bytes).unwrap();
        // Close: the member tabs are clean, so the close runs without prompts.
        h.app.run("workspace.close", json!({})).unwrap();
        assert!(h.app.scwks.is_none(), "the workspace is closed");
        // Reopen: every member resolves to its file.
        h.app.run("workspace.open", json!({"path": dest})).unwrap();
        let w = h.app.scwks.as_ref().unwrap();
        assert_eq!(w.name, "Life");
        assert_eq!(w.members.len(), 2);
        assert!(w.members.iter().all(|m| m.exists), "every member resolves after the reopen");
        assert_eq!(w.active.as_deref(), Some(bracket.as_str()), "the active member survived");
        // Change and save one member; the other stays exactly as it was.
        OpenWorkspace::open_member(&mut h.app, &bracket).unwrap();
        let plate_before = std::fs::read(&plate_file).unwrap();
        let bracket_before = std::fs::read(&bracket_file).unwrap();
        h.app.run("solid.box", json!({"length": 30, "width": 40, "height": 50})).unwrap();
        let reply = h.app.run("workspace.save", json!({})).unwrap();
        assert_eq!(reply["saving"], json!(true));
        // The changed member's write is in flight; the manifest waits. Answer the member.
        let (member_path, member_bytes, member_done) = writes.borrow_mut().remove(0);
        assert_eq!(member_path, bracket_file, "the changed member's file is the one written");
        assert_ne!(member_bytes, bracket_before, "the write carries the member's new work");
        member_done.send(Ok(())).unwrap();
        crate::save_job::tick(&mut h.app, false);
        // The manifest's write begins now; answer it.
        let (_manifest_path, _mb, manifest_done) = writes.borrow_mut().remove(0);
        manifest_done.send(Ok(())).unwrap();
        crate::save_job::tick(&mut h.app, false);
        assert!(!h.app.scwks.as_ref().unwrap().is_dirty(&h.app), "the workspace is clean once its writes are durable");
        assert_eq!(std::fs::read(&plate_file).unwrap(), plate_before, "the other member is untouched");
    }

    /// A first Save sent through the control channel answers after the write is durable, the way
    /// every browser workspace save does: the request's own `path` — nested under the command's
    /// parameters, the way `engine.execute` carries them — names the destination, and the reply
    /// waits for the manifest's acknowledgment instead of following the command.
    #[test]
    fn a_control_channel_first_save_answers_after_the_write_is_durable() {
        let mut h = Harness::new();
        let writes = browser_host(&mut h);
        h.app.run("workspace.new", json!({"name": "Ctrl"})).unwrap();
        let bracket = write_member_design(&h, "ctrl-bracket.sc");
        h.app.run("workspace.add_member", json!({"kind": "part_studio", "name": "Bracket", "file": bracket})).unwrap();
        let dest = h.dir.join("ctrl.scwks");
        let dest = dest.to_str().unwrap().to_string();
        let (req, rx) = crate::control::ControlRequest::new("engine.execute", json!({"command": "workspace.save", "params": {"path": dest}}));
        assert!(crate::control::host_workspace_save(&mut h.app, &req), "the save is intercepted for the browser's host storage");
        assert!(rx.try_recv().is_err(), "the reply waits for the write, it does not follow the command");
        crate::save_job::tick(&mut h.app, false);
        // The members were only just added, not dirty: the manifest write begins and is the only write.
        let (manifest_path, _bytes, manifest_done) = writes.borrow_mut().remove(0);
        assert_eq!(manifest_path, dest, "the first Save writes the manifest to the request's `path`");
        manifest_done.send(Ok(())).unwrap();
        crate::save_job::tick(&mut h.app, false);
        let reply = rx.try_recv().expect("the reply follows the durable write");
        assert_eq!(reply["ok"], json!(true));
        assert_eq!(reply["result"]["saved"], json!(true));
        assert_eq!(reply["result"]["path"], json!(dest));
        assert!(!h.app.scwks.as_ref().unwrap().dirty, "the workspace is clean once the manifest is durable");
    }

    /// A save of an already-saved workspace sent through the control channel answers after the
    /// writes are durable too: the member design's write is acknowledged first and the manifest's
    /// last, and the reply carries the saved shape only once both have landed.
    #[test]
    fn a_control_channel_save_of_a_saved_workspace_answers_after_both_writes() {
        let mut h = Harness::new();
        let writes = browser_host(&mut h);
        let (ws, id1, _id2, one, _two) = write_two_present(&h);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        OpenWorkspace::open_member(&mut h.app, &id1).unwrap();
        h.app.run("solid.box", json!({"length": 30, "width": 40, "height": 50})).unwrap();
        let (req, rx) = crate::control::ControlRequest::new("engine.execute", json!({"command": "workspace.save", "params": {}}));
        assert!(crate::control::host_workspace_save(&mut h.app, &req), "the save is intercepted for the browser's host storage");
        assert!(rx.try_recv().is_err(), "the reply waits for the writes, it does not follow the command");
        crate::save_job::tick(&mut h.app, false);
        let (member_path, _bytes, member_done) = writes.borrow_mut().remove(0);
        assert_eq!(member_path, one, "the dirty member's own file is the one written");
        member_done.send(Ok(())).unwrap();
        crate::save_job::tick(&mut h.app, false);
        assert!(rx.try_recv().is_err(), "the reply waits for the manifest write too");
        let (manifest_path, _bytes, manifest_done) = writes.borrow_mut().remove(0);
        assert_eq!(manifest_path, ws, "the manifest is written to the workspace's own file");
        manifest_done.send(Ok(())).unwrap();
        crate::save_job::tick(&mut h.app, false);
        let reply = rx.try_recv().expect("the reply follows the durable writes");
        assert_eq!(reply["ok"], json!(true));
        assert_eq!(reply["result"]["saved"], json!(true));
        assert!(!h.app.session.is_dirty(), "the member design took its saved state once acknowledged");
        assert!(!h.app.scwks.as_ref().unwrap().is_dirty(&h.app), "the workspace is clean once its writes are durable");
    }

    /// A control-channel save whose write fails answers with the error, not with success: the reply
    /// carries the failure once the write's acknowledgment says it did not land, and the workspace
    /// stays dirty and retryable the way the window's save does.
    #[test]
    fn a_control_channel_save_answers_with_the_error_when_a_write_fails() {
        let mut h = Harness::new();
        let writes = browser_host(&mut h);
        let (ws, id1, _id2, _one, _two) = write_two_present(&h);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        OpenWorkspace::open_member(&mut h.app, &id1).unwrap();
        h.app.run("solid.box", json!({"length": 30, "width": 40, "height": 50})).unwrap();
        let (req, rx) = crate::control::ControlRequest::new("engine.execute", json!({"command": "workspace.save", "params": {}}));
        assert!(crate::control::host_workspace_save(&mut h.app, &req));
        crate::save_job::tick(&mut h.app, false);
        let (_path, _bytes, member_done) = writes.borrow_mut().remove(0);
        member_done.send(Err("the storage is full".into())).unwrap();
        crate::save_job::tick(&mut h.app, false);
        let reply = rx.try_recv().expect("the failed write answers the reply");
        assert_eq!(reply["ok"], json!(false));
        let error = reply["error"].as_str().expect("the reply carries the error");
        assert!(error.contains("was not saved"), "{error}");
        assert!(h.app.session.is_dirty(), "the member's work is not durable, so it stays unsaved");
        assert!(h.app.scwks.as_ref().unwrap().is_dirty(&h.app), "the workspace stays dirty over a member that did not save");
    }

    /// A workspace save stays refused when one member's write fails while a sibling member's write is
    /// still in flight: the failure is seen on the tick it arrives, but the save must not answer saved
    /// once the sibling lands. The manifest is not written and the reply carries the error, so a member
    /// whose work never reached storage is never reported as saved. This is the multi-member shape of
    /// the single failed write, where the failure has to outlive the tick that first saw it.
    #[test]
    fn a_control_channel_save_stays_refused_when_one_member_fails_while_another_is_in_flight() {
        let mut h = Harness::new();
        let writes = browser_host(&mut h);
        let (ws, id1, id2, _one, _two) = write_two_present(&h);
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        // Both members are made dirty so the save prepares an acknowledged write for each. The last
        // one opened is the shown session, so the member whose write fails below is the active one.
        OpenWorkspace::open_member(&mut h.app, &id2).unwrap();
        h.app.run("solid.box", json!({"length": 10, "width": 10, "height": 10})).unwrap();
        OpenWorkspace::open_member(&mut h.app, &id1).unwrap();
        h.app.run("solid.box", json!({"length": 30, "width": 40, "height": 50})).unwrap();
        let (req, rx) = crate::control::ControlRequest::new("engine.execute", json!({"command": "workspace.save", "params": {}}));
        assert!(crate::control::host_workspace_save(&mut h.app, &req));
        crate::save_job::tick(&mut h.app, false);
        assert_eq!(writes.borrow().len(), 2, "both dirty members' writes are prepared");
        // One member's write fails while its sibling is still in flight: the failure is seen this tick.
        let (_failed_path, _failed_bytes, failed_done) = writes.borrow_mut().remove(0);
        failed_done.send(Err("the storage is full".into())).unwrap();
        crate::save_job::tick(&mut h.app, false);
        assert!(rx.try_recv().is_err(), "the save is not answered while a sibling write is in flight");
        // The sibling's write lands. The save must stay refused over the failed member: no manifest
        // write begins and the reply carries the error, even though the failure was seen an earlier tick.
        let (_landed_path, _landed_bytes, landed_done) = writes.borrow_mut().remove(0);
        landed_done.send(Ok(())).unwrap();
        crate::save_job::tick(&mut h.app, false);
        let reply = rx.try_recv().expect("the save answers once the last sibling write lands");
        assert_eq!(reply["ok"], json!(false), "the save stays refused over the failed member");
        let error = reply["error"].as_str().expect("the reply carries the error");
        assert!(error.contains("was not saved"), "{error}");
        assert!(writes.borrow().is_empty(), "the manifest is not written over the failed member");
        assert!(h.app.session.is_dirty(), "the failed member's work is not durable, so it stays unsaved");
        assert!(h.app.scwks.as_ref().unwrap().is_dirty(&h.app), "the workspace stays dirty over the member that did not save");
    }

    /// The close prompt's Save in the browser waits for the same durability as every other save:
    /// the workspace stays open while its first Save writes through host storage, and closes only
    /// once the manifest write is acknowledged.
    #[test]
    fn a_browser_close_prompt_save_closes_only_once_the_first_save_is_durable() {
        let mut h = Harness::new();
        let writes = browser_host(&mut h);
        h.app.run("workspace.new", json!({"name": "Fresh"})).unwrap();
        let part = write_member_design(&h, "part.sc");
        h.app.run("workspace.add_member", json!({"kind": "part_studio", "name": "One", "file": part})).unwrap();
        let dest = h.dir.join("fresh.scwks");
        let picked = dest.to_str().unwrap().to_string();
        let pick_answer = picked.clone();
        h.app.services.pick_save = Some(Box::new(move |_, _| Box::pin(std::future::ready(Some(pick_answer.clone())))));
        h.app.run("workspace.close", json!({})).unwrap();
        assert!(h.app.scwks.as_ref().unwrap().close_pending);
        crate::scwks::answer_workspace_close(&mut h.app, crate::documents::Answer::Save);
        crate::file_picker::tick(&mut h.app, &h.ctx);
        assert!(h.app.scwks.is_some(), "the workspace stays open while its first Save writes");
        assert!(h.app.workspace_saving.is_some(), "the first Save is under way through host storage");
        // The members were only just added, not dirty: the manifest write is the only write.
        crate::save_job::tick(&mut h.app, false);
        let (manifest_path, _bytes, manifest_done) = writes.borrow_mut().remove(0);
        assert_eq!(manifest_path, picked, "the close prompt's Save writes the manifest to the chosen file");
        manifest_done.send(Ok(())).unwrap();
        crate::save_job::tick(&mut h.app, false);
        assert!(h.app.scwks.is_none(), "the workspace closes once the first Save is durable");
        assert!(!dest.exists(), "the stand-in writes nothing to disk; the acknowledged bytes are the save");
    }

    /// The close prompt's Save in the browser whose write fails leaves the workspace open and
    /// retryable: the close simply does not happen, and the failure is reported the way every
    /// failed save reports.
    #[test]
    fn a_browser_close_prompt_save_that_fails_leaves_the_workspace_open() {
        let mut h = Harness::new();
        let writes = browser_host(&mut h);
        h.app.run("workspace.new", json!({"name": "Fresh"})).unwrap();
        let part = write_member_design(&h, "part.sc");
        h.app.run("workspace.add_member", json!({"kind": "part_studio", "name": "One", "file": part})).unwrap();
        let dest = h.dir.join("fresh.scwks");
        let picked = dest.to_str().unwrap().to_string();
        let pick_answer = picked.clone();
        h.app.services.pick_save = Some(Box::new(move |_, _| Box::pin(std::future::ready(Some(pick_answer.clone())))));
        h.app.run("workspace.close", json!({})).unwrap();
        crate::scwks::answer_workspace_close(&mut h.app, crate::documents::Answer::Save);
        crate::file_picker::tick(&mut h.app, &h.ctx);
        crate::save_job::tick(&mut h.app, false);
        let (_path, _bytes, manifest_done) = writes.borrow_mut().remove(0);
        manifest_done.send(Err("the storage is full".into())).unwrap();
        crate::save_job::tick(&mut h.app, false);
        assert!(h.app.scwks.is_some(), "the workspace stays open over a failed first Save");
        assert!(h.app.scwks.as_ref().unwrap().dirty, "the workspace stays dirty and retryable");
        assert!(h.app.status.as_ref().is_some_and(|(_, _, error)| *error), "the failed save is reported");
    }

    /// A member whose file is gone is reported missing, not fatal; when its file comes back, the
    /// next refresh sees it again.
    #[test]
    fn a_missing_member_is_reported_and_recovers_when_its_file_returns() {
        let mut h = Harness::new();
        let ws = make_workspace(&h, "proj.scwks");
        let part = write_member_design(&h, "part.sc");
        let id = add_member_engine(&ws, "part_studio", "Bracket", Some(&part));
        h.app.run("workspace.open", json!({"path": ws})).unwrap();
        let member_exists = |h: &Harness| h.app.scwks.as_ref().unwrap().members.iter().find(|m| m.id == id).unwrap().exists;
        let missing_names = |h: &Harness| h.app.scwks.as_ref().unwrap().missing.clone();
        assert!(member_exists(&h), "the member resolves while its file is there");
        std::fs::remove_file(&part).unwrap();
        super::refresh_members(&mut h.app, &ws).unwrap();
        assert!(!member_exists(&h), "the gone file is reported");
        assert_eq!(missing_names(&h), vec!["Bracket".to_string()]);
        write_member_design(&h, "part.sc");
        super::refresh_members(&mut h.app, &ws).unwrap();
        assert!(member_exists(&h), "the member recovers when its file returns");
        assert!(missing_names(&h).is_empty());
    }
}
