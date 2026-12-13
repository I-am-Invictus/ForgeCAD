//! The workspace commands: the headless, file-level form of the workspace operations
//! (`workspace.new`, `workspace.open`, `workspace.list`, `workspace.save`, `workspace.save_as`,
//! `workspace.check`, `workspace.add_member`, `workspace.remove_member`, `workspace.rename_member`,
//! `workspace.reorder_member`, `workspace.set_active`).
//!
//! A workspace is a manifest file (`.scwks`) grouping a project's designs and drawings
//! (`solidcraft_workspace`). These commands are stateless: each names the workspace file by
//! `path`, reads it (or creates it), edits the manifest and writes it back atomically. No workspace
//! state enters the [`Session`](crate::Session) — the window keeps the open-workspace state and
//! orchestrates member tabs on top of these results, exactly as it does for `document.list` /
//! `document.activate` / `document.close` ([`super::documents`]). So `workspace.close` and
//! `workspace.update_references` are not here: they are window orchestration (a later milestone),
//! and a headless caller has nothing to close and no open members to update.
//!
//! Every command is `.noundo()` and `.doc_only()`: they change files, never the open design's
//! undo history or evaluated model. A member id is 13 characters of base32 as a saved manifest
//! writes it ([`solidcraft_workspace::ids`]); a member's `kind` is its snake-case word.

use serde::de::DeserializeOwned;
use serde_json::Value;
use solidcraft_workspace::{Member, MemberKind, Workspace, ids};

use super::CommandSpec;
use crate::params::bad;
use crate::schema::workspace::{
    MemberView, WorkspaceAddMemberParams, WorkspaceCheckParams, WorkspaceCheckResult, WorkspaceListParams, WorkspaceListResult,
    WorkspaceMemberResult, WorkspaceNewParams, WorkspaceNewResult, WorkspaceOpenParams, WorkspaceOpenResult, WorkspaceRemoveMemberParams,
    WorkspaceRemoveMemberResult, WorkspaceRenameMemberParams, WorkspaceReorderMemberParams, WorkspaceReorderResult, WorkspaceSaveAsParams,
    WorkspaceSaveParams, WorkspaceSavedResult, WorkspaceSetActiveParams, WorkspaceSetActiveResult,
};
use crate::schema::{TypedContract, output_schema_for};
use crate::{EngineError, Result, Session};

const NEW_CONTRACT: TypedContract<WorkspaceNewParams> = TypedContract::new();
const OPEN_CONTRACT: TypedContract<WorkspaceOpenParams> = TypedContract::new();
const LIST_CONTRACT: TypedContract<WorkspaceListParams> = TypedContract::new();
const SAVE_CONTRACT: TypedContract<WorkspaceSaveParams> = TypedContract::new();
const SAVE_AS_CONTRACT: TypedContract<WorkspaceSaveAsParams> = TypedContract::new();
const CHECK_CONTRACT: TypedContract<WorkspaceCheckParams> = TypedContract::new();
const ADD_MEMBER_CONTRACT: TypedContract<WorkspaceAddMemberParams> = TypedContract::new();
const REMOVE_MEMBER_CONTRACT: TypedContract<WorkspaceRemoveMemberParams> = TypedContract::new();
const RENAME_MEMBER_CONTRACT: TypedContract<WorkspaceRenameMemberParams> = TypedContract::new();
const REORDER_MEMBER_CONTRACT: TypedContract<WorkspaceReorderMemberParams> = TypedContract::new();
const SET_ACTIVE_CONTRACT: TypedContract<WorkspaceSetActiveParams> = TypedContract::new();

/// The name a workspace gets when `workspace.new` is given none.
const DEFAULT_NAME: &str = "Untitled Workspace";

pub static COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("workspace.new", "New Workspace", crate::checked!("workspace.new", new))
        .any_part()
        .noundo()
        .doc_only()
        .contract(&NEW_CONTRACT)
        .output(output_schema_for::<WorkspaceNewResult>)
        .params("name?: the new workspace's name (1 to 256 bytes, not only spaces, without control characters; default \"Untitled Workspace\"); path?: the .scwks file to save it in (refused when a file is already there) → id, name, path; makes an empty workspace and saves it when `path` is given, only a template otherwise. Stateless: no workspace state enters the session"),
    CommandSpec::new("workspace.open", "Open Workspace", crate::checked!("workspace.open", open))
        .any_part()
        .noundo()
        .doc_only()
        .read_only()
        .contract(&OPEN_CONTRACT)
        .output(output_schema_for::<WorkspaceOpenResult>)
        .params("path: the .scwks workspace file → id, name, active, members: [{id, kind, name, path, exists}], missing: [names]; reads and validates the manifest and reports each member's file, making missing files known, not fatal. Read-only"),
    CommandSpec::new("workspace.list", "List Workspace Members", crate::checked!("workspace.list", list))
        .any_part()
        .noundo()
        .doc_only()
        .read_only()
        .contract(&LIST_CONTRACT)
        .output(output_schema_for::<WorkspaceListResult>)
        .params("path: the .scwks workspace file → id, name, members: [{id, kind, name, path, exists}]; the members of a saved workspace file, the headless truth of it. Read-only"),
    CommandSpec::new("workspace.save", "Save Workspace", crate::checked!("workspace.save", save))
        .any_part()
        .noundo()
        .doc_only()
        .contract(&SAVE_CONTRACT)
        .output(output_schema_for::<WorkspaceSavedResult>)
        .params("path: the .scwks workspace file → id, name, path, member_count; re-reads, re-validates and writes the manifest back atomically, keeping a .bak. Member files are never touched"),
    CommandSpec::new("workspace.save_as", "Save Workspace As", crate::checked!("workspace.save_as", save_as))
        .any_part()
        .noundo()
        .doc_only()
        .contract(&SAVE_AS_CONTRACT)
        .output(output_schema_for::<WorkspaceSavedResult>)
        .params("path: the .scwks workspace file; new_path: the new .scwks file → id, name, path, member_count; writes the workspace to `new_path`, rebasing each member's path to the new file's folder by the one rule every link follows"),
    CommandSpec::new("workspace.check", "Check Workspace", crate::checked!("workspace.check", check))
        .any_part()
        .noundo()
        .doc_only()
        .read_only()
        .contract(&CHECK_CONTRACT)
        .output(output_schema_for::<WorkspaceCheckResult>)
        .params("path: the .scwks workspace file → member_count, missing_count, members: [{id, kind, name, path, exists}]; whether each member's file is on disk. Read-only"),
    CommandSpec::new("workspace.add_member", "Add Workspace Member", crate::checked!("workspace.add_member", add_member))
        .any_part()
        .noundo()
        .doc_only()
        .contract(&ADD_MEMBER_CONTRACT)
        .output(output_schema_for::<WorkspaceMemberResult>)
        .params("path: the .scwks workspace file; kind: part_studio|assembly|drawing; name: the member's display name; file?: the member's file, kept relative to the workspace folder (it need not exist) → member: {id, kind, name, path, exists}, member_count; records a member with a fresh id and writes the manifest"),
    CommandSpec::new("workspace.remove_member", "Remove Workspace Member", crate::checked!("workspace.remove_member", remove_member))
        .any_part()
        .noundo()
        .doc_only()
        .contract(&REMOVE_MEMBER_CONTRACT)
        .output(output_schema_for::<WorkspaceRemoveMemberResult>)
        .params("path: the .scwks workspace file; id: the member's id → removed_id, member_count; drops the member from the manifest and writes it. The member's file is kept on disk"),
    CommandSpec::new("workspace.rename_member", "Rename Workspace Member", crate::checked!("workspace.rename_member", rename_member))
        .any_part()
        .noundo()
        .doc_only()
        .contract(&RENAME_MEMBER_CONTRACT)
        .output(output_schema_for::<WorkspaceMemberResult>)
        .params("path: the .scwks workspace file; id: the member's id; name: the new display name → member: {id, kind, name, path, exists}, member_count; renames the member in the manifest only — the member's file is never rewritten — and writes it"),
    CommandSpec::new("workspace.reorder_member", "Reorder Workspace Member", crate::checked!("workspace.reorder_member", reorder_member))
        .any_part()
        .noundo()
        .doc_only()
        .contract(&REORDER_MEMBER_CONTRACT)
        .output(output_schema_for::<WorkspaceReorderResult>)
        .params("path: the .scwks workspace file; id: the member to move; before?: the member to place it before (left out, it moves to the end) → members: [{id, kind, name, path, exists}]; changes the display order in the manifest and writes it"),
    CommandSpec::new("workspace.set_active", "Set Active Workspace Member", crate::checked!("workspace.set_active", set_active))
        .any_part()
        .noundo()
        .doc_only()
        .contract(&SET_ACTIVE_CONTRACT)
        .output(output_schema_for::<WorkspaceSetActiveResult>)
        .params("path: the .scwks workspace file; id: the member's id → active; makes that member the one shown last and writes the manifest"),
];

/// `p` as the contract type `P`; no parameters at all (`null`) is the empty object.
fn parse<P: DeserializeOwned>(cmd: &str, p: &Value) -> Result<P> {
    if !p.is_null() && !p.is_object() {
        return Err(bad(cmd, "parameters must be a JSON object"));
    }
    let p = if p.is_null() { Value::Object(Default::default()) } else { p.clone() };
    serde_json::from_value(p).map_err(|e| bad(cmd, e.to_string()))
}

fn reply(cmd: &str, reply: impl serde::Serialize) -> Result<Value> {
    serde_json::to_value(reply).map_err(|e| bad(cmd, e.to_string()))
}

/// Whether `path` is one a command takes: not blank, under 4096 bytes (the same rule every file
/// command keeps).
fn workspace_path(cmd: &str, path: &str) -> Result<()> {
    if !super::file::usable_path(path) {
        return Err(bad(cmd, "`path` must be a whole path, not blank and under 4096 bytes"));
    }
    Ok(())
}

/// The workspace saved at `path`, read and validated; a file that is not a workspace, or breaks its
/// rules, is refused with the reason.
fn load(cmd: &str, path: &str) -> Result<Workspace> {
    workspace_path(cmd, path)?;
    solidcraft_io::read_workspace_file(path).map_err(|e| EngineError::Other(format!("{path}: {e}")))
}

/// The workspace written to `path` atomically, keeping a `.bak`; its rules are checked first, so a
/// refusal leaves the file it replaces as it was.
fn store(cmd: &str, path: &str, workspace: &Workspace) -> Result<()> {
    workspace_path(cmd, path)?;
    workspace.validate().map_err(|e| EngineError::Other(e.to_string()))?;
    solidcraft_io::save_workspace_file(path, workspace).map_err(|e| EngineError::Other(format!("{path}: {e}")))
}

/// A member as a command reports it: its id in base32, its kind's word, its name, its file made
/// whole against the workspace folder, and whether that file is on storage — the disk, or the
/// browser's own files, which [`solidcraft_io::vfs::exists`] knows how to ask in both places.
fn member_view(workspace_path: &str, member: &Member) -> MemberView {
    let (path, exists) = match &member.path {
        Some(stored) => {
            let whole = super::design_link::resolve(Some(workspace_path), stored);
            let shown = whole.to_string_lossy().into_owned();
            let exists = solidcraft_io::vfs::exists(&shown);
            (Some(shown), exists)
        }
        None => (None, false),
    };
    MemberView { id: ids::encode(member.id), kind: kind_word(member.kind).to_string(), name: member.name.clone(), path, exists }
}

/// A member kind's snake-case word, as a command reports it.
fn kind_word(kind: MemberKind) -> &'static str {
    match kind {
        MemberKind::PartStudio => "part_studio",
        MemberKind::Assembly => "assembly",
        MemberKind::Drawing => "drawing",
    }
}

/// `word` as a member kind; anything but the three words is refused.
fn parse_kind(cmd: &str, word: &str) -> Result<MemberKind> {
    match word {
        "part_studio" => Ok(MemberKind::PartStudio),
        "assembly" => Ok(MemberKind::Assembly),
        "drawing" => Ok(MemberKind::Drawing),
        _ => Err(bad(cmd, "`kind` must be \"part_studio\", \"assembly\" or \"drawing\"")),
    }
}

/// `text` as a member id: 13 characters of base32 as `workspace.open` gives it; anything else is
/// refused.
fn decode_id(cmd: &str, text: &str) -> Result<u64> {
    ids::decode(text).ok_or_else(|| bad(cmd, format!("`id` is not a member id: {text:?} (13 characters of base32, as workspace.open gives it)")))
}

fn new(_s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "workspace.new";
    let WorkspaceNewParams { name, path } = parse(cmd, p)?;
    let workspace = Workspace::new(name.as_deref().unwrap_or(DEFAULT_NAME)).map_err(|e| EngineError::Other(e.to_string()))?;
    let saved = match path {
        Some(path) => {
            workspace_path(cmd, &path)?;
            if solidcraft_io::vfs::exists(&path) {
                return Err(bad(cmd, format!("{path}: a file is already there; workspace.new makes a new workspace, not a replacement")));
            }
            store(cmd, &path, &workspace)?;
            Some(path)
        }
        None => None,
    };
    reply(cmd, WorkspaceNewResult { id: workspace.id, name: workspace.name, path: saved, param_warnings: Vec::new() })
}

fn open(_s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "workspace.open";
    let WorkspaceOpenParams { path } = parse(cmd, p)?;
    let workspace = load(cmd, &path)?;
    let members: Vec<MemberView> = workspace.members.iter().map(|m| member_view(&path, m)).collect();
    let missing = members.iter().filter(|m| !m.exists).map(|m| m.name.clone()).collect();
    let active = workspace.active.map(ids::encode);
    reply(cmd, WorkspaceOpenResult { id: workspace.id, name: workspace.name, active, members, missing, param_warnings: Vec::new() })
}

fn list(_s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "workspace.list";
    let WorkspaceListParams { path } = parse(cmd, p)?;
    let workspace = load(cmd, &path)?;
    let members: Vec<MemberView> = workspace.members.iter().map(|m| member_view(&path, m)).collect();
    reply(cmd, WorkspaceListResult { id: workspace.id, name: workspace.name, members, param_warnings: Vec::new() })
}

fn save(_s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "workspace.save";
    let WorkspaceSaveParams { path } = parse(cmd, p)?;
    let workspace = load(cmd, &path)?;
    let member_count = workspace.members.len();
    store(cmd, &path, &workspace)?;
    reply(cmd, WorkspaceSavedResult { id: workspace.id, name: workspace.name, path, member_count, param_warnings: Vec::new() })
}

fn save_as(_s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "workspace.save_as";
    let WorkspaceSaveAsParams { path, new_path } = parse(cmd, p)?;
    let mut workspace = load(cmd, &path)?;
    workspace_path(cmd, &new_path)?;
    for member in &mut workspace.members {
        if let Some(stored) = &member.path {
            member.path = Some(super::design_link::rebase(stored, Some(&path), &new_path));
        }
    }
    let member_count = workspace.members.len();
    store(cmd, &new_path, &workspace)?;
    reply(cmd, WorkspaceSavedResult { id: workspace.id, name: workspace.name, path: new_path, member_count, param_warnings: Vec::new() })
}

fn check(_s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "workspace.check";
    let WorkspaceCheckParams { path } = parse(cmd, p)?;
    let workspace = load(cmd, &path)?;
    let members: Vec<MemberView> = workspace.members.iter().map(|m| member_view(&path, m)).collect();
    let missing_count = members.iter().filter(|m| !m.exists).count();
    reply(cmd, WorkspaceCheckResult { member_count: members.len(), missing_count, members, param_warnings: Vec::new() })
}

fn add_member(_s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "workspace.add_member";
    let WorkspaceAddMemberParams { path, kind, name, file } = parse(cmd, p)?;
    let mut workspace = load(cmd, &path)?;
    let kind = parse_kind(cmd, &kind)?;
    let stored_file = match file.as_deref() {
        Some(file) => {
            if !super::file::usable_path(file) {
                return Err(bad(cmd, "`file` must be a whole path, not blank and under 4096 bytes"));
            }
            Some(super::design_link::stored(Some(&path), std::path::Path::new(file)))
        }
        None => None,
    };
    let mut source = ids::IdSource::from_entropy();
    let id = workspace.add_member(&mut source, kind, &name, stored_file.as_deref()).map_err(|e| EngineError::Other(e.to_string()))?;
    let member = workspace.member(id).ok_or_else(|| EngineError::Other("the member just added is not in the workspace".into()))?;
    let view = member_view(&path, member);
    let member_count = workspace.members.len();
    store(cmd, &path, &workspace)?;
    reply(cmd, WorkspaceMemberResult { member: view, member_count, param_warnings: Vec::new() })
}

fn remove_member(_s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "workspace.remove_member";
    let WorkspaceRemoveMemberParams { path, id } = parse(cmd, p)?;
    let mut workspace = load(cmd, &path)?;
    let id_num = decode_id(cmd, &id)?;
    let index = workspace.members.iter().position(|m| m.id == id_num).ok_or_else(|| bad(cmd, format!("the workspace has no member {id:?}")))?;
    workspace.members.remove(index);
    if workspace.active == Some(id_num) {
        workspace.active = None;
    }
    let member_count = workspace.members.len();
    store(cmd, &path, &workspace)?;
    reply(cmd, WorkspaceRemoveMemberResult { removed_id: ids::encode(id_num), member_count, param_warnings: Vec::new() })
}

fn rename_member(_s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "workspace.rename_member";
    let WorkspaceRenameMemberParams { path, id, name } = parse(cmd, p)?;
    let mut workspace = load(cmd, &path)?;
    let id_num = decode_id(cmd, &id)?;
    let index = workspace.members.iter().position(|m| m.id == id_num).ok_or_else(|| bad(cmd, format!("the workspace has no member {id:?}")))?;
    workspace.members[index].name = name;
    let view = member_view(&path, workspace.member(id_num).ok_or_else(|| EngineError::Other("the member is gone".into()))?);
    let member_count = workspace.members.len();
    store(cmd, &path, &workspace)?;
    reply(cmd, WorkspaceMemberResult { member: view, member_count, param_warnings: Vec::new() })
}

fn reorder_member(_s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "workspace.reorder_member";
    let WorkspaceReorderMemberParams { path, id, before } = parse(cmd, p)?;
    let mut workspace = load(cmd, &path)?;
    let id_num = decode_id(cmd, &id)?;
    let from = workspace.members.iter().position(|m| m.id == id_num).ok_or_else(|| bad(cmd, format!("the workspace has no member {id:?}")))?;
    let member = workspace.members.remove(from);
    let to = match before.as_deref() {
        Some(before) => {
            let before_id = decode_id(cmd, before)?;
            if before_id == id_num {
                return Err(bad(cmd, "`before` names the member being moved"));
            }
            workspace.members.iter().position(|m| m.id == before_id).ok_or_else(|| bad(cmd, format!("the workspace has no member {before:?}")))?
        }
        None => workspace.members.len(),
    };
    workspace.members.insert(to, member);
    store(cmd, &path, &workspace)?;
    let members: Vec<MemberView> = workspace.members.iter().map(|m| member_view(&path, m)).collect();
    reply(cmd, WorkspaceReorderResult { members, param_warnings: Vec::new() })
}

fn set_active(_s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "workspace.set_active";
    let WorkspaceSetActiveParams { path, id } = parse(cmd, p)?;
    let mut workspace = load(cmd, &path)?;
    let id_num = decode_id(cmd, &id)?;
    if workspace.member(id_num).is_none() {
        return Err(bad(cmd, format!("the workspace has no member {id:?}")));
    }
    workspace.active = Some(id_num);
    store(cmd, &path, &workspace)?;
    reply(cmd, WorkspaceSetActiveResult { active: Some(ids::encode(id_num)), param_warnings: Vec::new() })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use serde_json::json;

    use crate::Session;
    use crate::schema::output_schema_for;
    use crate::schema::tests::conforms;
    use crate::schema::workspace::{
        WorkspaceCheckResult, WorkspaceListResult, WorkspaceMemberResult, WorkspaceNewResult, WorkspaceOpenResult, WorkspaceRemoveMemberResult,
        WorkspaceReorderResult, WorkspaceSavedResult, WorkspaceSetActiveResult,
    };

    use super::*;

    /// A fresh folder for one test, cleaned up when the test ends.
    fn folder(test: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let _ = test;
        dir
    }

    fn path_of(dir: &tempfile::TempDir, name: &str) -> String {
        dir.path().join(name).to_string_lossy().into_owned()
    }

    /// A saved workspace with one member whose file exists, and one with no file.
    fn populated(dir: &tempfile::TempDir) -> (String, String, String) {
        let ws = path_of(dir, "proj.scwks");
        let mut s = Session::default();
        s.execute("workspace.new", &json!({"name": "Bracket project", "path": ws})).unwrap();
        let part = path_of(dir, "bracket.sc");
        std::fs::write(&part, b"").unwrap();
        let added = s.execute("workspace.add_member", &json!({"path": ws, "kind": "part_studio", "name": "Bracket", "file": part})).unwrap();
        let bracket = added["member"]["id"].as_str().unwrap().to_string();
        s.execute("workspace.add_member", &json!({"path": ws, "kind": "drawing", "name": "Sheet 1"})).unwrap();
        (ws, bracket, part)
    }

    /// `workspace.new` makes a template, saves it when given a path, and refuses a file already there.
    #[test]
    fn new_makes_a_workspace_and_saves_it_when_given_a_path() {
        let dir = folder("new");
        let mut s = Session::default();
        let template = s.execute("workspace.new", &json!({"name": "Test"})).unwrap();
        assert_eq!(template["name"], json!("Test"), "{template}");
        assert_eq!(template["path"], json!(null), "{template}");
        assert!(!template["id"].as_str().unwrap().is_empty());
        let schema = output_schema_for::<WorkspaceNewResult>();
        assert!(conforms(schema.as_value(), schema.as_value(), &template), "{template}");

        let path = path_of(&dir, "w.scwks");
        let saved = s.execute("workspace.new", &json!({"name": "Saved", "path": path})).unwrap();
        assert_eq!(saved["path"], json!(path), "{saved}");
        assert!(std::path::Path::new(&path).exists());
        let again = s.execute("workspace.new", &json!({"path": path})).unwrap_err();
        assert!(again.to_string().contains("already"), "{again}");
    }

    /// `workspace.new` with no name makes "Untitled Workspace".
    #[test]
    fn new_defaults_its_name() {
        let mut s = Session::default();
        let made = s.execute("workspace.new", &json!({})).unwrap();
        assert_eq!(made["name"], json!("Untitled Workspace"), "{made}");
    }

    /// `workspace.open` and `workspace.list` report the members, their resolved paths and which files
    /// are missing; a missing file is reported, not fatal.
    #[test]
    fn open_and_list_report_members_and_missing_files() {
        let dir = folder("open");
        let (ws, _bracket, part) = populated(&dir);
        let mut s = Session::default();
        let opened = s.execute("workspace.open", &json!({"path": ws})).unwrap();
        assert_eq!(opened["name"], json!("Bracket project"), "{opened}");
        assert_eq!(opened["members"].as_array().unwrap().len(), 2, "{opened}");
        let bracket = &opened["members"][0];
        assert_eq!(bracket["kind"], json!("part_studio"), "{bracket}");
        assert_eq!(bracket["name"], json!("Bracket"), "{bracket}");
        assert_eq!(bracket["path"], json!(part), "{bracket}");
        assert_eq!(bracket["exists"], json!(true), "{bracket}");
        let sheet = &opened["members"][1];
        assert_eq!(sheet["kind"], json!("drawing"), "{sheet}");
        assert_eq!(sheet["path"], json!(null), "{sheet}");
        assert_eq!(sheet["exists"], json!(false), "{sheet}");
        assert_eq!(opened["missing"], json!(["Sheet 1"]), "{opened}");
        assert_eq!(opened["active"], json!(null), "{opened}");
        let schema = output_schema_for::<WorkspaceOpenResult>();
        assert!(conforms(schema.as_value(), schema.as_value(), &opened), "{opened}");

        let listed = s.execute("workspace.list", &json!({"path": ws})).unwrap();
        assert_eq!(listed["members"], opened["members"], "{listed}");
        let schema = output_schema_for::<WorkspaceListResult>();
        assert!(conforms(schema.as_value(), schema.as_value(), &listed), "{listed}");
    }

    /// A member whose file is named but absent reports `exists: false` with its resolved path, and is
    /// listed as missing without failing the open.
    #[test]
    fn a_missing_member_file_is_reported_not_fatal() {
        let dir = folder("missing");
        let ws = path_of(&dir, "proj.scwks");
        let mut s = Session::default();
        s.execute("workspace.new", &json!({"path": ws})).unwrap();
        let gone = path_of(&dir, "gone.scdwg");
        let added = s.execute("workspace.add_member", &json!({"path": ws, "kind": "drawing", "name": "Ghost", "file": gone})).unwrap();
        assert_eq!(added["member"]["exists"], json!(false), "{added}");
        let opened = s.execute("workspace.open", &json!({"path": ws})).unwrap();
        assert_eq!(opened["members"][0]["path"], json!(gone), "{opened}");
        assert_eq!(opened["members"][0]["exists"], json!(false), "{opened}");
        assert_eq!(opened["missing"], json!(["Ghost"]), "{opened}");
        let checked = s.execute("workspace.check", &json!({"path": ws})).unwrap();
        assert_eq!(checked["member_count"], json!(1), "{checked}");
        assert_eq!(checked["missing_count"], json!(1), "{checked}");
        let schema = output_schema_for::<WorkspaceCheckResult>();
        assert!(conforms(schema.as_value(), schema.as_value(), &checked), "{checked}");
    }

    /// `workspace.save` re-reads and re-writes the manifest, keeping it valid.
    #[test]
    fn save_rereads_and_rewrites() {
        let dir = folder("save");
        let (ws, _bracket, _part) = populated(&dir);
        let mut s = Session::default();
        let before = s.execute("workspace.open", &json!({"path": ws})).unwrap();
        let saved = s.execute("workspace.save", &json!({"path": ws})).unwrap();
        assert_eq!(saved["member_count"], json!(2), "{saved}");
        assert_eq!(saved["path"], json!(ws), "{saved}");
        let after = s.execute("workspace.open", &json!({"path": ws})).unwrap();
        assert_eq!(after["members"], before["members"], "{after}");
        let schema = output_schema_for::<WorkspaceSavedResult>();
        assert!(conforms(schema.as_value(), schema.as_value(), &saved), "{saved}");
    }

    /// `workspace.save_as` writes to a new file and rebases each member's path to the new folder, so
    /// a member still resolves to the same file.
    #[test]
    fn save_as_rebases_member_paths() {
        let dir = folder("save_as");
        let (ws, _bracket, part) = populated(&dir);
        let mut s = Session::default();
        let new_path = path_of(&dir, "sub/proj.scwks");
        std::fs::create_dir_all(std::path::Path::new(&new_path).parent().unwrap()).unwrap();
        let saved = s.execute("workspace.save_as", &json!({"path": ws, "new_path": new_path})).unwrap();
        assert_eq!(saved["path"], json!(new_path), "{saved}");
        assert!(std::path::Path::new(&new_path).exists());
        let opened = s.execute("workspace.open", &json!({"path": new_path})).unwrap();
        // The member still resolves to the original bracket.sc, now relative to the new folder.
        assert_eq!(opened["members"][0]["path"], json!(part), "{opened}");
        assert_eq!(opened["members"][0]["exists"], json!(true), "{opened}");
    }

    /// The member operations: add, rename, reorder, set_active, remove — each writes the manifest and
    /// reports the new state.
    #[test]
    fn member_operations_edit_and_persist() {
        let dir = folder("members");
        let (ws, bracket, _part) = populated(&dir);
        let mut s = Session::default();

        let renamed = s.execute("workspace.rename_member", &json!({"path": ws, "id": bracket, "name": "Bracket v2"})).unwrap();
        assert_eq!(renamed["member"]["name"], json!("Bracket v2"), "{renamed}");
        assert_eq!(renamed["member"]["id"], json!(bracket), "{renamed}");
        let schema = output_schema_for::<WorkspaceMemberResult>();
        assert!(conforms(schema.as_value(), schema.as_value(), &renamed), "{renamed}");

        // A second member, then reorder the first before it.
        let second = s.execute("workspace.add_member", &json!({"path": ws, "kind": "assembly", "name": "Assy"})).unwrap();
        let second_id = second["member"]["id"].as_str().unwrap().to_string();
        let reordered = s.execute("workspace.reorder_member", &json!({"path": ws, "id": second_id, "before": bracket})).unwrap();
        let order: Vec<&str> = reordered["members"].as_array().unwrap().iter().map(|m| m["id"].as_str().unwrap()).collect();
        // Assy was last; moving it before Bracket puts the two at the front, Sheet 1 after them.
        assert_eq!(&order[..2], &[second_id.as_str(), bracket.as_str()], "{reordered}");
        let schema = output_schema_for::<WorkspaceReorderResult>();
        assert!(conforms(schema.as_value(), schema.as_value(), &reordered), "{reordered}");

        let active = s.execute("workspace.set_active", &json!({"path": ws, "id": bracket})).unwrap();
        assert_eq!(active["active"], json!(bracket), "{active}");
        let schema = output_schema_for::<WorkspaceSetActiveResult>();
        assert!(conforms(schema.as_value(), schema.as_value(), &active), "{active}");
        let opened = s.execute("workspace.open", &json!({"path": ws})).unwrap();
        assert_eq!(opened["active"], json!(bracket), "{opened}");

        let removed = s.execute("workspace.remove_member", &json!({"path": ws, "id": bracket})).unwrap();
        assert_eq!(removed["removed_id"], json!(bracket), "{removed}");
        // Three members (Bracket v2, Sheet 1, Assy); removing Bracket v2 leaves two.
        assert_eq!(removed["member_count"], json!(2), "{removed}");
        let schema = output_schema_for::<WorkspaceRemoveMemberResult>();
        assert!(conforms(schema.as_value(), schema.as_value(), &removed), "{removed}");
        // Removing the active member clears it.
        let opened = s.execute("workspace.open", &json!({"path": ws})).unwrap();
        assert_eq!(opened["active"], json!(null), "{opened}");
        assert_eq!(opened["members"].as_array().unwrap().len(), 2, "{opened}");
    }

    /// Reordering moves a member to the end when `before` is left out.
    #[test]
    fn reorder_without_before_moves_to_the_end() {
        let dir = folder("reorder");
        let ws = path_of(&dir, "proj.scwks");
        let mut s = Session::default();
        s.execute("workspace.new", &json!({"path": ws})).unwrap();
        let mut order = Vec::new();
        for name in ["A", "B", "C"] {
            let added = s.execute("workspace.add_member", &json!({"path": ws, "kind": "part_studio", "name": name})).unwrap();
            order.push(added["member"]["id"].as_str().unwrap().to_string());
        }
        let moved = s.execute("workspace.reorder_member", &json!({"path": ws, "id": order[0]})).unwrap();
        let got: Vec<&str> = moved["members"].as_array().unwrap().iter().map(|m| m["id"].as_str().unwrap()).collect();
        assert_eq!(got, vec![order[1].as_str(), order[2].as_str(), order[0].as_str()], "{moved}");
    }

    /// Member ids are stable across save and reopen, never 0, and never repeated within a workspace.
    #[test]
    fn member_ids_are_stable_unique_and_never_zero() {
        let dir = folder("ids");
        let ws = path_of(&dir, "proj.scwks");
        let mut s = Session::default();
        s.execute("workspace.new", &json!({"path": ws})).unwrap();
        let mut first = Vec::new();
        for i in 0..20 {
            let added = s.execute("workspace.add_member", &json!({"path": ws, "kind": "part_studio", "name": format!("Part {i}")})).unwrap();
            first.push(added["member"]["id"].as_str().unwrap().to_string());
        }
        let unique: std::collections::BTreeSet<&String> = first.iter().collect();
        assert_eq!(unique.len(), first.len(), "ids repeat: {first:?}");
        assert!(first.iter().all(|id| ids::decode(id).is_some()), "an id is not base32: {first:?}");
        // Reopen: the same ids, in the same order.
        let opened = s.execute("workspace.open", &json!({"path": ws})).unwrap();
        let again: Vec<&str> = opened["members"].as_array().unwrap().iter().map(|m| m["id"].as_str().unwrap()).collect();
        assert_eq!(again, first.iter().map(|s| s.as_str()).collect::<Vec<_>>(), "{opened}");
    }

    /// A whole workspace survives a save and reopen exactly: members, kinds, names, paths, active.
    #[test]
    fn a_workspace_round_trips_through_a_file() {
        let dir = folder("round_trip");
        let (ws, bracket, part) = populated(&dir);
        let mut s = Session::default();
        s.execute("workspace.set_active", &json!({"path": ws, "id": bracket})).unwrap();
        let before = s.execute("workspace.open", &json!({"path": ws})).unwrap();
        // "Close" is a drop (the engine is stateless); reopening reads the file again.
        let after = s.execute("workspace.open", &json!({"path": ws})).unwrap();
        assert_eq!(after, before, "the reopen differs from the save");
        assert_eq!(after["active"], json!(bracket), "{after}");
        assert_eq!(after["members"][0]["path"], json!(part), "{after}");
    }

    /// Opening a file that is not a workspace, or that is not there, is refused with the reason.
    #[test]
    fn a_non_workspace_or_missing_file_is_refused() {
        let dir = folder("refused");
        let mut s = Session::default();
        // A design file is not a workspace.
        let design = path_of(&dir, "part.sc");
        s.execute("file.new", &json!({"name": "Part"})).unwrap();
        s.execute("solid.box", &json!({"length": 1, "width": 1, "height": 1})).unwrap();
        s.execute("file.save", &json!({"path": design})).unwrap();
        let err = s.execute("workspace.open", &json!({"path": design})).unwrap_err();
        assert!(err.to_string().to_lowercase().contains("workspace"), "{err}");
        // A file that is not a container at all.
        let plain = path_of(&dir, "notes.txt");
        std::fs::write(&plain, b"not a container").unwrap();
        let err = s.execute("workspace.open", &json!({"path": plain})).unwrap_err();
        assert!(err.to_string().to_lowercase().contains("workspace"), "{err}");
        // A file that is not there.
        let missing = s.execute("workspace.open", &json!({"path": path_of(&dir, "gone.scwks")})).unwrap_err();
        assert!(!missing.to_string().is_empty());
        // A blank path and a stray key are refused.
        assert!(s.execute("workspace.open", &json!({"path": "  "})).is_err());
        assert!(s.execute("workspace.open", &json!({"path": path_of(&dir, "x"), "bogus": 1})).is_err(), "a stray key is refused");
    }

    /// Hostile parameters to every command are refused, never panicked on.
    #[test]
    fn hostile_params_are_refused() {
        let dir = folder("hostile");
        let (ws, bracket, _part) = populated(&dir);
        let mut s = Session::default();
        let bad_id = "not-an-id";
        for params in [json!({}), json!({"path": 7}), json!({"path": ""}), json!([]), json!(null)] {
            assert!(s.execute("workspace.open", &params).is_err(), "open accepted {params}");
        }
        // A bad member id, a bad kind, a member that is not there.
        assert!(s.execute("workspace.rename_member", &json!({"path": ws, "id": bad_id, "name": "x"})).is_err());
        assert!(s.execute("workspace.add_member", &json!({"path": ws, "kind": "sketch", "name": "x"})).is_err());
        assert!(s.execute("workspace.remove_member", &json!({"path": ws, "id": bad_id})).is_err());
        assert!(s.execute("workspace.set_active", &json!({"path": ws, "id": bad_id})).is_err());
        assert!(s.execute("workspace.reorder_member", &json!({"path": ws, "id": bad_id})).is_err());
        // A member id the workspace does not have.
        let absent = ids::encode(12345);
        assert!(s.execute("workspace.remove_member", &json!({"path": ws, "id": absent})).is_err());
        assert!(s.execute("workspace.set_active", &json!({"path": ws, "id": absent})).is_err());
        // The member being moved cannot be before itself.
        assert!(s.execute("workspace.reorder_member", &json!({"path": ws, "id": bracket, "before": bracket})).is_err());
        // A stray key on a member operation.
        assert!(s.execute("workspace.add_member", &json!({"path": ws, "kind": "part_studio", "name": "x", "bogus": 1})).is_err());
        // `workspace.new` refuses an unusable path without writing (the fuzz test skips its `path` key).
        assert!(s.execute("workspace.new", &json!({"path": ""})).is_err());
        assert!(s.execute("workspace.new", &json!({"path": "x".repeat(4096)})).is_err());
    }

    /// Workspace commands leave the session's open design as it was: no workspace state enters it.
    #[test]
    fn workspace_commands_do_not_touch_the_open_design() {
        let dir = folder("isolation");
        let (ws, _bracket, _part) = populated(&dir);
        let mut s = Session::default();
        s.execute("file.new", &json!({"name": "Keep me"})).unwrap();
        s.execute("solid.box", &json!({"length": 2, "width": 2, "height": 2})).unwrap();
        let document_id = s.document_id.clone();
        let features = s.doc.features.len();
        s.execute("workspace.add_member", &json!({"path": ws, "kind": "part_studio", "name": "Extra"})).unwrap();
        s.execute("workspace.open", &json!({"path": ws})).unwrap();
        assert_eq!(s.document_id, document_id, "the session's design changed");
        assert_eq!(s.doc.features.len(), features, "the session's design changed");
        assert_eq!(s.doc.name, "Keep me", "the session's design changed");
    }
}
