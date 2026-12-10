//! Contracts and result types for the workspace commands (`workspace.new`, `workspace.open`,
//! `workspace.list`, `workspace.save`, `workspace.save_as`, `workspace.check`,
//! `workspace.add_member`, `workspace.remove_member`, `workspace.rename_member`,
//! `workspace.reorder_member`, `workspace.set_active`).
//!
//! A workspace is a manifest file (`.scwks`) grouping the designs and drawings of one project
//! (`solidcraft_workspace`). These commands are stateless and file-level, the form the headless
//! engine takes: each names the workspace file by `path`, reads it (or creates it), edits the
//! manifest and writes it back. No workspace state enters the [`Session`](crate::Session); the
//! window keeps the open-workspace state and orchestrates member tabs on top of these results, the
//! way it does for `document.list` / `document.activate` / `document.close`
//! ([`super::documents`]).
//!
//! A member id is 13 characters of Crockford base32 ([`solidcraft_workspace::ids`]), the form a
//! saved manifest uses, so a client that cannot hold a `u64` still addresses members exactly; the
//! workspace's own `id` is the manifest's saved identity string. A member's `kind` is its
//! snake-case word: `part_studio`, `assembly` or `drawing`. A member's `path` is resolved against
//! the workspace file's folder and is whole here, as a design link keeps its path in memory.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One file a workspace groups, as a command reports it: its stable id, its kind, its display
/// name, the member's file made whole against the workspace folder, and whether that file is on
/// disk now. A member with no file yet has `path: null` and `exists: false`.
#[derive(Debug, Serialize, JsonSchema)]
pub struct MemberView {
    /// The member's id, 13 characters of base32 as the manifest writes it.
    pub id: String,
    /// What kind of file the member is: `part_studio`, `assembly` or `drawing`.
    pub kind: String,
    /// The display name inside the workspace.
    pub name: String,
    /// The member's file made whole against the workspace folder, or null while the member has no
    /// file yet.
    pub path: Option<String>,
    /// Whether the member's file is on disk now; false with no file or a missing one.
    pub exists: bool,
}

/// What `workspace.new` returns: the workspace it made, and where it was saved if it was.
#[derive(Debug, Serialize, JsonSchema)]
pub struct WorkspaceNewResult {
    /// The workspace's saved identity, kept across Save As and moves.
    pub id: String,
    /// The workspace's name.
    pub name: String,
    /// The file the workspace was saved in, or null when `path` was not given (the template was
    /// only made, not written).
    pub path: Option<String>,
    /// In the warn parameter-check mode: what the call's parameters got wrong.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub param_warnings: Vec<String>,
}

/// What `workspace.open` returns: the manifest as read, and each member with its file's presence.
/// This is the open-workspace result the window builds its state from; `missing` names the members
/// whose files are not on disk, which is reported, not fatal.
#[derive(Debug, Serialize, JsonSchema)]
pub struct WorkspaceOpenResult {
    /// The workspace's saved identity.
    pub id: String,
    /// The workspace's name.
    pub name: String,
    /// The member shown last when the workspace was saved, or null when none is.
    pub active: Option<String>,
    /// The members in display order, each with its file made whole and its presence.
    pub members: Vec<MemberView>,
    /// The names of the members whose files are not on disk; empty when every file is there.
    pub missing: Vec<String>,
    /// In the warn parameter-check mode: what the call's parameters got wrong.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub param_warnings: Vec<String>,
}

/// What `workspace.list` returns: the members of a saved workspace file, the headless truth of it.
#[derive(Debug, Serialize, JsonSchema)]
pub struct WorkspaceListResult {
    /// The workspace's saved identity.
    pub id: String,
    /// The workspace's name.
    pub name: String,
    /// The members in display order, each with its file made whole and its presence.
    pub members: Vec<MemberView>,
    /// In the warn parameter-check mode: what the call's parameters got wrong.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub param_warnings: Vec<String>,
}

/// What `workspace.save` and `workspace.save_as` return: the workspace as written, and where.
#[derive(Debug, Serialize, JsonSchema)]
pub struct WorkspaceSavedResult {
    /// The workspace's saved identity.
    pub id: String,
    /// The workspace's name.
    pub name: String,
    /// The file the workspace was written to.
    pub path: String,
    /// How many members the written manifest groups.
    pub member_count: usize,
    /// In the warn parameter-check mode: what the call's parameters got wrong.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub param_warnings: Vec<String>,
}

/// What `workspace.check` returns: how many members there are, how many of their files are missing,
/// and each member with its file's presence.
#[derive(Debug, Serialize, JsonSchema)]
pub struct WorkspaceCheckResult {
    /// How many members the manifest groups.
    pub member_count: usize,
    /// How many of those members have no file on disk.
    pub missing_count: usize,
    /// The members in display order, each with its file made whole and its presence.
    pub members: Vec<MemberView>,
    /// In the warn parameter-check mode: what the call's parameters got wrong.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub param_warnings: Vec<String>,
}

/// What `workspace.add_member` and `workspace.rename_member` return: the member as it now stands,
/// and how many members the manifest groups.
#[derive(Debug, Serialize, JsonSchema)]
pub struct WorkspaceMemberResult {
    /// The member as it now stands, with its file made whole and its presence.
    pub member: MemberView,
    /// How many members the manifest groups after the change.
    pub member_count: usize,
    /// In the warn parameter-check mode: what the call's parameters got wrong.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub param_warnings: Vec<String>,
}

/// What `workspace.remove_member` returns: the id of the member removed and how many remain. The
/// member's file is kept on disk; only the manifest entry goes.
#[derive(Debug, Serialize, JsonSchema)]
pub struct WorkspaceRemoveMemberResult {
    /// The id of the member that was removed.
    pub removed_id: String,
    /// How many members the manifest groups after the removal.
    pub member_count: usize,
    /// In the warn parameter-check mode: what the call's parameters got wrong.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub param_warnings: Vec<String>,
}

/// What `workspace.reorder_member` returns: the members in their new display order.
#[derive(Debug, Serialize, JsonSchema)]
pub struct WorkspaceReorderResult {
    /// The members in display order after the move, each with its file made whole and its presence.
    pub members: Vec<MemberView>,
    /// In the warn parameter-check mode: what the call's parameters got wrong.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub param_warnings: Vec<String>,
}

/// What `workspace.set_active` returns: the member now shown last.
#[derive(Debug, Serialize, JsonSchema)]
pub struct WorkspaceSetActiveResult {
    /// The id of the member now active, or null when the workspace has no members to make active.
    pub active: Option<String>,
    /// In the warn parameter-check mode: what the call's parameters got wrong.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub param_warnings: Vec<String>,
}

/// `workspace.new` parameters. Both are optional: a name for the new workspace (default
/// "Untitled Workspace"), and the file to save it in (left out, the template is only made, not
/// written).
#[derive(Debug, Default, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceNewParams {
    /// The new workspace's name; 1 to 256 bytes, not only spaces, without control characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The `.scwks` file to save the new workspace in; left out, nothing is written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// `workspace.open` parameters: the workspace file to read.
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceOpenParams {
    /// The `.scwks` workspace file to read and validate.
    pub path: String,
}

/// `workspace.list` parameters: the saved workspace file to list.
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceListParams {
    /// The `.scwks` workspace file whose members to list.
    pub path: String,
}

/// `workspace.save` parameters: the workspace file to re-write.
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceSaveParams {
    /// The `.scwks` workspace file to re-read, re-validate and write back atomically.
    pub path: String,
}

/// `workspace.save_as` parameters: the workspace file and the new file to write it to.
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceSaveAsParams {
    /// The `.scwks` workspace file to read.
    pub path: String,
    /// The new `.scwks` file to write the workspace to; the member paths are rebased to this file's
    /// folder by the rule every link follows.
    pub new_path: String,
}

/// `workspace.check` parameters: the workspace file to check.
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceCheckParams {
    /// The `.scwks` workspace file whose members' files to check.
    pub path: String,
}

/// `workspace.add_member` parameters: the workspace file, and the member to record in it.
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceAddMemberParams {
    /// The `.scwks` workspace file to add the member to.
    pub path: String,
    /// What kind of file the member is: `part_studio`, `assembly` or `drawing`.
    pub kind: String,
    /// The member's display name inside the workspace.
    pub name: String,
    /// The member's file, made whole then kept relative to the workspace folder; left out, the
    /// member has no file yet. The file need not exist: a member may name a file to be created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

/// `workspace.remove_member` parameters: the workspace file and the member to drop from it.
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceRemoveMemberParams {
    /// The `.scwks` workspace file to remove the member from.
    pub path: String,
    /// The member's id, as `workspace.open` or `workspace.list` gives it.
    pub id: String,
}

/// `workspace.rename_member` parameters: the workspace file, the member, and its new name.
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceRenameMemberParams {
    /// The `.scwks` workspace file whose member to rename.
    pub path: String,
    /// The member's id, as `workspace.open` or `workspace.list` gives it.
    pub id: String,
    /// The member's new display name inside the workspace; the member's file is never rewritten.
    pub name: String,
}

/// `workspace.reorder_member` parameters: the workspace file, the member to move, and the member to
/// move it before.
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceReorderMemberParams {
    /// The `.scwks` workspace file whose member order to change.
    pub path: String,
    /// The id of the member to move.
    pub id: String,
    /// The id of the member to place `id` before; left out, `id` moves to the end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
}

/// `workspace.set_active` parameters: the workspace file and the member to make active.
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceSetActiveParams {
    /// The `.scwks` workspace file whose active member to set.
    pub path: String,
    /// The id of the member to make active, as `workspace.open` or `workspace.list` gives it.
    pub id: String,
}
