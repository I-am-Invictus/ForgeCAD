//! The workspace data model: the manifest, its members, their kinds, and the rules a manifest
//! must keep.
//!
//! A [`Workspace`] groups the designs and drawings of one project. It holds no geometry: every
//! [`Member`] is an ordinary SolidCraft file that saves, autosaves, recovers and opens on its
//! own. The rules here are what reading a manifest checks and what every edit keeps; they mirror
//! the rules a drawing keeps (`solidcraft_doc::drawing`), because a workspace manifest is the
//! same kind of record.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::ids::{self, IdSource};
use crate::metadata::Metadata;
use crate::{Result, WorkspaceError};

/// The most members a workspace may group (the most drawings a design holds, `MAX_DRAWINGS`).
pub const MAX_MEMBERS: usize = 1000;
/// The longest name of a workspace or a member, in bytes (a drawing's `MAX_NAME_BYTES`).
pub const MAX_NAME_BYTES: usize = 256;
/// The largest workspace manifest read, as JSON text. The data model holds no bytes, so the
/// reader enforces this bound before it deserializes (milestone M2 phase 1A-T3).
pub const MAX_MANIFEST_BYTES: usize = 1 << 20;

/// The workspace format this build writes and reads: `solidcraft-workspace/1`. A manifest carries
/// it in its `format`; the io reader accepts exactly this and refuses any other, and the versioning
/// and upgrade machinery is a later task (milestone M2 phase 1A-T2).
pub const FORMAT_V1: &str = "solidcraft-workspace/1";

/// What kind of file a member is. The kind is a workspace's grouping, not a new file kind: a
/// Part Studio and an assembly are both designs, a drawing is a drawing file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemberKind {
    /// A design used for parts: its own timeline, bodies, origin.
    PartStudio,
    /// A design used to bring parts together: components, occurrences, joints; its parts arrive
    /// as design links.
    Assembly,
    /// A `.scdwg` drawing file.
    Drawing,
}

impl MemberKind {
    /// The extension a file of this kind carries by convention: `.sc` for a Part Studio's
    /// design, `.scasm` for an assembly's (a label on the same bytes), `.scdwg` for a drawing.
    pub fn extension(self) -> &'static str {
        match self {
            MemberKind::PartStudio => "sc",
            MemberKind::Assembly => "scasm",
            MemberKind::Drawing => "scdwg",
        }
    }
}

/// One file a workspace groups.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Member {
    /// A random nonzero `u64` from an [`IdSource`]: stable within the workspace, never reused,
    /// never 0 (0 is a design's root). Written in a file as 13 characters of base32
    /// ([`solidcraft_geom::ids`]), so it survives a round trip exactly.
    #[serde(with = "crate::ids")]
    pub id: u64,
    /// What kind of file the member is.
    pub kind: MemberKind,
    /// The display name inside the workspace. Deliberately not synced with the design's own
    /// name: renaming a member never rewrites a file.
    pub name: String,
    /// The member's file: whole in memory (as a design link keeps its path); relative to the
    /// workspace file's folder, with `/` separators, in a saved manifest; `None` while the
    /// member has no file yet. A Save As rebases these by the rule every link follows; that
    /// rebasing lives with the commands that write files, not here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// A workspace: the product's "Document" — a manifest grouping the designs and drawings of one
/// project. It holds no geometry; every member is a file of its own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    /// `solidcraft-workspace/N`: the format this build writes, whatever the file said.
    pub format: String,
    /// The changes of `format` this workspace has while they are pending. Empty, and not saved,
    /// otherwise; the pending machinery arrives with the format family (1A-T2).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub format_pending: Vec<String>,
    /// Stable identity of this workspace, kept across Save As and moves.
    pub id: String,
    /// The workspace's name.
    pub name: String,
    /// Members in display order; ids are stable for a member's life.
    pub members: Vec<Member>,
    /// The member id shown last when the workspace was saved. Ids, not paths or names, carry
    /// this, so renames and moves never break it.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "crate::ids::option")]
    pub active: Option<u64>,
    /// The workspace's properties, the same free-form map designs keep.
    #[serde(default, skip_serializing_if = "Metadata::is_empty")]
    pub metadata: Metadata,
}

impl Workspace {
    /// An empty workspace named `name`, with a fresh identity.
    pub fn new(name: &str) -> Result<Workspace> {
        check_name(name, "the workspace's")?;
        Ok(Workspace {
            format: FORMAT_V1.to_string(),
            format_pending: Vec::new(),
            id: ids::new_workspace_id(),
            name: name.to_string(),
            members: Vec::new(),
            active: None,
            metadata: Metadata::default(),
        })
    }

    /// The record's rules: what reading a manifest checks, and what every edit keeps.
    pub fn validate(&self) -> Result<()> {
        check_name(&self.name, "the workspace's")?;
        if self.members.len() > MAX_MEMBERS {
            return Err(WorkspaceError::Invalid(format!("a workspace groups at most {MAX_MEMBERS} members")));
        }
        let mut seen = BTreeSet::new();
        for member in &self.members {
            check_name(&member.name, "a member's")?;
            if member.id == 0 {
                return Err(WorkspaceError::Invalid("a member has the id 0, which is never one".into()));
            }
            if !seen.insert(member.id) {
                return Err(WorkspaceError::Invalid(format!("two members have the id {}", ids::encode(member.id))));
            }
            if let Some(path) = &member.path {
                check_member_path(path)?;
            }
        }
        if let Some(active) = self.active
            && !self.members.iter().any(|member| member.id == active)
        {
            return Err(WorkspaceError::Invalid(format!("the active member {} is not one of the workspace's members", ids::encode(active))));
        }
        Ok(())
    }

    /// An id for a new member: one no member of the workspace has, from `id_source`, which never
    /// gives one twice.
    pub fn allocate_id(&self, id_source: &mut IdSource) -> Result<u64> {
        id_source.next(&self.member_ids().collect())
    }

    /// Adds a member of `kind` named `name` at `path` (or with no file yet), giving it a fresh
    /// id, and returns that id. The member's own rules are checked before anything is added.
    pub fn add_member(&mut self, id_source: &mut IdSource, kind: MemberKind, name: &str, path: Option<&str>) -> Result<u64> {
        check_name(name, "a member's")?;
        if let Some(path) = path {
            check_member_path(path)?;
        }
        if self.members.len() >= MAX_MEMBERS {
            return Err(WorkspaceError::Invalid(format!("a workspace groups at most {MAX_MEMBERS} members")));
        }
        let id = self.allocate_id(id_source)?;
        self.members.push(Member { id, kind, name: name.to_string(), path: path.map(str::to_owned) });
        Ok(id)
    }

    /// The member with this id, if the workspace has one.
    pub fn member(&self, id: u64) -> Option<&Member> {
        self.members.iter().find(|member| member.id == id)
    }

    /// The ids the workspace's members hold.
    fn member_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.members.iter().map(|member| member.id)
    }
}

/// A name: 1 to [`MAX_NAME_BYTES`] bytes, not only spaces, without control characters — the rule
/// a drawing's names keep.
fn check_name(name: &str, whose: &str) -> Result<()> {
    if name.trim().is_empty() || name.len() > MAX_NAME_BYTES || name.chars().any(char::is_control) {
        return Err(WorkspaceError::Invalid(format!("{whose} name is 1 to {MAX_NAME_BYTES} bytes, not only spaces, without control characters")));
    }
    Ok(())
}

/// A member's path: not empty, not only spaces, without control characters — the rule a drawing
/// source's path keeps. Its length is bounded by the manifest's only, and whether a path is
/// absolute or climbs out of the workspace folder is for the file system and the commands that
/// write files to judge, never this record: as with a drawing, `a/../p.sc` and `p.sc` can name
/// one file, and only the file system can say.
fn check_member_path(path: &str) -> Result<()> {
    if path.trim().is_empty() || path.chars().any(char::is_control) {
        return Err(WorkspaceError::Invalid("a member's path is not empty, not only spaces, without control characters".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn source() -> IdSource {
        IdSource::seeded(42)
    }

    /// A new workspace is empty, named, identified and valid.
    #[test]
    fn a_new_workspace_is_empty_and_valid() {
        let workspace = Workspace::new("Bracket project").unwrap();
        assert_eq!(workspace.format, FORMAT_V1);
        assert!(workspace.format_pending.is_empty());
        assert!(!workspace.id.is_empty());
        assert_eq!(workspace.name, "Bracket project");
        assert!(workspace.members.is_empty());
        assert_eq!(workspace.active, None);
        assert!(workspace.metadata.is_empty());
        workspace.validate().unwrap();
    }

    /// A workspace with no usable name is refused before it exists.
    #[test]
    fn a_new_workspace_refuses_a_bad_name() {
        let long = "x".repeat(MAX_NAME_BYTES + 1);
        for name in ["", "   ", "a\nb", "a\0b", long.as_str()] {
            assert!(Workspace::new(name).is_err(), "{name:?}");
        }
    }

    /// A member of every kind is added with its fields kept.
    #[test]
    fn members_of_every_kind_are_added() {
        let mut workspace = Workspace::new("Test").unwrap();
        let mut source = source();
        let part = workspace.add_member(&mut source, MemberKind::PartStudio, "Bracket", Some("bracket.sc")).unwrap();
        let assembly = workspace.add_member(&mut source, MemberKind::Assembly, "Assembly", Some("assembly.scasm")).unwrap();
        let drawing = workspace.add_member(&mut source, MemberKind::Drawing, "Drawing 1", Some("drawing.scdwg")).unwrap();
        let bare = workspace.add_member(&mut source, MemberKind::PartStudio, "Plate", None).unwrap();
        assert_eq!(
            workspace.members.iter().map(|m| m.kind).collect::<Vec<_>>(),
            [MemberKind::PartStudio, MemberKind::Assembly, MemberKind::Drawing, MemberKind::PartStudio]
        );
        assert_eq!(workspace.member(part).unwrap().path.as_deref(), Some("bracket.sc"));
        assert_eq!(workspace.member(assembly).unwrap().name, "Assembly");
        assert_eq!(workspace.member(drawing).unwrap().kind, MemberKind::Drawing);
        assert_eq!(workspace.member(bare).unwrap().path, None);
        workspace.validate().unwrap();
    }

    /// Added ids are nonzero and never repeat, and a seeded source gives the same ids again.
    #[test]
    fn added_ids_are_unique_and_never_zero() {
        let mut workspace = Workspace::new("Test").unwrap();
        let mut first = IdSource::seeded(7);
        let mut second = IdSource::seeded(7);
        for _ in 0..50 {
            workspace.add_member(&mut first, MemberKind::PartStudio, "Part", None).unwrap();
        }
        let ids = workspace.members.iter().map(|m| m.id).collect::<Vec<_>>();
        assert_eq!(ids.len(), 50);
        assert!(ids.iter().all(|id| *id != 0));
        assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), 50);
        // The same seed gives the same ids, in the same order.
        let mut replay = Workspace::new("Test").unwrap();
        for _ in 0..50 {
            replay.add_member(&mut second, MemberKind::PartStudio, "Part", None).unwrap();
        }
        assert_eq!(replay.members.iter().map(|m| m.id).collect::<Vec<_>>(), ids);
    }

    /// A whole workspace survives a round trip exactly, and validates after it.
    #[test]
    fn round_trip_keeps_everything() {
        let mut workspace = Workspace::new("Bracket project").unwrap();
        let mut source = source();
        let bracket = workspace.add_member(&mut source, MemberKind::PartStudio, "Bracket", Some("bracket.sc")).unwrap();
        workspace.add_member(&mut source, MemberKind::PartStudio, "Plate", None).unwrap();
        let drawing = workspace.add_member(&mut source, MemberKind::Drawing, "Drawing 1", Some("drawings/drawing.scdwg")).unwrap();
        workspace.add_member(&mut source, MemberKind::Assembly, "Assembly", Some("assembly.scasm")).unwrap();
        workspace.active = Some(drawing);
        workspace.metadata.0.insert("project".into(), json!("Bracket"));
        let text = serde_json::to_string(&workspace).unwrap();
        let back: Workspace = serde_json::from_str(&text).unwrap();
        assert_eq!(back, workspace);
        back.validate().unwrap();
        assert_eq!(back.active, Some(drawing));
        assert_eq!(back.metadata.0.get("project").unwrap(), &json!("Bracket"));
        assert!(back.member(bracket).is_some());
    }

    /// An empty workspace round trips, with its optional fields left out and its members empty.
    #[test]
    fn round_trip_an_empty_workspace() {
        let workspace = Workspace::new("Empty").unwrap();
        let text = serde_json::to_string(&workspace).unwrap();
        assert!(text.contains("\"members\":[]"), "{text}");
        assert!(!text.contains("\"active\""), "{text}");
        assert!(!text.contains("\"metadata\""), "{text}");
        assert!(!text.contains("\"format_pending\""), "{text}");
        let back: Workspace = serde_json::from_str(&text).unwrap();
        assert_eq!(back, workspace);
        back.validate().unwrap();
    }

    /// Ids are written as 13 characters of base32 text, not as JSON numbers, so a `u64` past
    /// what JavaScript holds exactly still survives a round trip.
    #[test]
    fn ids_are_written_as_base32_text() {
        let member = Member { id: 32, kind: MemberKind::PartStudio, name: "Bracket".into(), path: None };
        let text = serde_json::to_string(&member).unwrap();
        assert!(text.contains("\"0000000000010\""), "{text}");
        assert_eq!(serde_json::from_str::<Member>(&text).unwrap(), member);
        let mut workspace = Workspace::new("Test").unwrap();
        workspace.active = Some(u64::MAX);
        let text = serde_json::to_string(&workspace).unwrap();
        assert!(text.contains("\"active\":\"fzzzzzzzzzzzz\""), "{text}");
        assert_eq!(serde_json::from_str::<Workspace>(&text).unwrap().active, Some(u64::MAX));
    }

    /// A kind is written in snake case and read back; an unknown or mis-spelled kind is refused.
    #[test]
    fn kinds_name_their_file_extension_and_spelling() {
        assert_eq!(MemberKind::PartStudio.extension(), "sc");
        assert_eq!(MemberKind::Assembly.extension(), "scasm");
        assert_eq!(MemberKind::Drawing.extension(), "scdwg");
        for (kind, text) in
            [(MemberKind::PartStudio, "\"part_studio\""), (MemberKind::Assembly, "\"assembly\""), (MemberKind::Drawing, "\"drawing\"")]
        {
            assert_eq!(serde_json::to_string(&kind).unwrap(), text);
            assert_eq!(serde_json::from_str::<MemberKind>(text).unwrap(), kind);
        }
        for bad in ["\"PartStudio\"", "\"Sketch\"", "\"PART_STUDIO\"", "3"] {
            assert!(serde_json::from_str::<MemberKind>(bad).is_err(), "{bad}");
        }
    }

    /// Two members with one id are refused, and the refusal names the id as a file writes it.
    #[test]
    fn validate_refuses_duplicate_ids() {
        let mut workspace = Workspace::new("Test").unwrap();
        workspace.members.push(Member { id: 5, kind: MemberKind::PartStudio, name: "A".into(), path: None });
        workspace.members.push(Member { id: 5, kind: MemberKind::PartStudio, name: "B".into(), path: None });
        let error = workspace.validate().unwrap_err();
        assert!(error.to_string().contains("two members have the id 0000000000005"), "{error}");
    }

    /// The id 0 is never a member's.
    #[test]
    fn validate_refuses_id_zero() {
        let mut workspace = Workspace::new("Test").unwrap();
        workspace.members.push(Member { id: 0, kind: MemberKind::PartStudio, name: "A".into(), path: None });
        assert!(workspace.validate().unwrap_err().to_string().contains("id 0"));
    }

    /// A member's name keeps the drawing's name rules.
    #[test]
    fn validate_refuses_bad_member_names() {
        for name in ["", "   ", "a\nb", "a\tb", &"x".repeat(MAX_NAME_BYTES + 1)] {
            let mut workspace = Workspace::new("Test").unwrap();
            workspace.members.push(Member { id: 1, kind: MemberKind::PartStudio, name: name.into(), path: None });
            assert!(workspace.validate().is_err(), "{name:?}");
        }
    }

    /// A member's path keeps the drawing source's path rules; a path that climbs out or is whole
    /// is this record's to keep and the file system's to judge, so it is accepted here.
    #[test]
    fn validate_refuses_bad_member_paths() {
        for path in ["", "   ", "a\nb", "a\0b"] {
            let mut workspace = Workspace::new("Test").unwrap();
            workspace.members.push(Member { id: 1, kind: MemberKind::PartStudio, name: "A".into(), path: Some(path.into()) });
            assert!(workspace.validate().is_err(), "{path:?}");
        }
        for path in ["../elsewhere.sc", "/absolute.sc", "C:\\windows.sc", "a/../p.sc", "drawings/drawing.scdwg"] {
            let mut workspace = Workspace::new("Test").unwrap();
            workspace.members.push(Member { id: 1, kind: MemberKind::PartStudio, name: "A".into(), path: Some(path.into()) });
            workspace.validate().unwrap();
        }
    }

    /// The active member is one of the workspace's members; none is allowed.
    #[test]
    fn validate_refuses_a_dangling_active() {
        let mut workspace = Workspace::new("Test").unwrap();
        workspace.members.push(Member { id: 1, kind: MemberKind::PartStudio, name: "A".into(), path: None });
        workspace.active = Some(1);
        workspace.validate().unwrap();
        workspace.active = Some(999);
        assert!(workspace.validate().unwrap_err().to_string().contains("active member"));
        workspace.active = None;
        workspace.validate().unwrap();
    }

    /// At most [`MAX_MEMBERS`] members: the last one fits, one more is refused, both by adding
    /// and by validating.
    #[test]
    fn the_member_count_limit() {
        let mut workspace = Workspace::new("Test").unwrap();
        let mut source = IdSource::seeded(3);
        for index in 0..MAX_MEMBERS {
            workspace.add_member(&mut source, MemberKind::PartStudio, &format!("Part {index}"), None).unwrap();
        }
        workspace.validate().unwrap();
        assert!(workspace.add_member(&mut source, MemberKind::PartStudio, "One too many", None).is_err());
        let mut over = Workspace::new("Test").unwrap();
        over.members =
            (0..=MAX_MEMBERS).map(|index| Member { id: index as u64 + 1, kind: MemberKind::PartStudio, name: "P".into(), path: None }).collect();
        assert!(over.validate().unwrap_err().to_string().contains("at most"));
    }

    /// The name limit is bytes, not characters: a multi-byte name counts each byte.
    #[test]
    fn the_name_limit_is_bytes() {
        Workspace::new(&"a".repeat(MAX_NAME_BYTES)).unwrap();
        assert!(Workspace::new(&"a".repeat(MAX_NAME_BYTES + 1)).is_err());
        // 128 two-byte characters are 256 bytes and fit; one more character does not.
        let mut workspace = Workspace::new("Test").unwrap();
        workspace.members.push(Member { id: 1, kind: MemberKind::PartStudio, name: "é".repeat(MAX_NAME_BYTES / 2), path: None });
        workspace.validate().unwrap();
        let mut over = Workspace::new("Test").unwrap();
        over.members.push(Member { id: 1, kind: MemberKind::PartStudio, name: "é".repeat(MAX_NAME_BYTES / 2 + 1), path: None });
        assert!(over.validate().is_err());
    }

    /// Hostile or malformed serialized input is refused with an error, never a panic.
    #[test]
    fn hostile_json_is_refused_not_panicked() {
        for text in ["", "null", "[]", "42", "\"workspace\"", "{", "{\"format\":", "not json at all"] {
            assert!(serde_json::from_str::<Workspace>(text).is_err(), "{text}");
        }
        refused_manifest(|v| {
            v.as_object_mut().unwrap().remove("format");
        });
        refused_manifest(|v| {
            v["format"] = json!(1);
        });
        refused_manifest(|v| {
            v.as_object_mut().unwrap().remove("id");
        });
        refused_manifest(|v| {
            v.as_object_mut().unwrap().remove("name");
        });
        refused_manifest(|v| {
            v.as_object_mut().unwrap().remove("members");
        });
        refused_manifest(|v| {
            v["bogus"] = json!(1);
        });
        refused_manifest(|v| {
            v["members"] = json!({});
        });
        refused_manifest(|v| {
            v["members"][0]["kind"] = json!("Sketch");
        });
        refused_manifest(|v| {
            v["members"][0]["kind"] = json!("PartStudio");
        });
        refused_manifest(|v| {
            v["members"][0].as_object_mut().unwrap().remove("kind");
        });
        refused_manifest(|v| {
            v["members"][0]["bogus"] = json!(1);
        });
        refused_manifest(|v| {
            v["members"][0]["id"] = json!(32);
        });
        refused_manifest(|v| {
            v["members"][0]["id"] = json!("0000000000000");
        });
        refused_manifest(|v| {
            v["members"][0]["id"] = json!("ZZZZZZZZZZZZZ");
        });
        refused_manifest(|v| {
            v["members"][0]["id"] = json!("000000000001");
        });
        refused_manifest(|v| {
            v["members"][0]["id"] = json!(null);
        });
        refused_manifest(|v| {
            v["active"] = json!(32);
        });
        refused_manifest(|v| {
            v["active"] = json!("0000000000000");
        });
        refused_manifest(|v| {
            v["metadata"] = json!(42);
        });
    }

    /// One manifest every hostile case above starts from: valid, with one member.
    fn valid_manifest() -> Value {
        json!({
            "format": "solidcraft-workspace/1",
            "id": "0123456789abcdef0123456789abcdef-1",
            "name": "Test",
            "members": [
                { "id": "0000000000001", "kind": "part_studio", "name": "Bracket", "path": "bracket.sc" }
            ]
        })
    }

    /// Makes one otherwise valid manifest hostile and asserts it is refused, never panicked on.
    fn refused_manifest(mutate: impl FnOnce(&mut Value)) {
        let mut value = valid_manifest();
        mutate(&mut value);
        let text = value.to_string();
        assert!(serde_json::from_str::<Workspace>(&text).is_err(), "{text}");
    }

    /// A manifest with the one member and nothing else opens and validates.
    #[test]
    fn a_minimal_manifest_opens() {
        let workspace: Workspace = serde_json::from_str(&valid_manifest().to_string()).unwrap();
        workspace.validate().unwrap();
        assert_eq!(workspace.members.len(), 1);
        assert_eq!(workspace.active, None);
        assert!(workspace.metadata.is_empty());
    }
}
