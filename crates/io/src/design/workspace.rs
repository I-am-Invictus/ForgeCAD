//! Workspace files (`.scwks`): a [`Workspace`] manifest saved as a SolidCraft container.
//!
//! A workspace container is a design container holding `workspace.json` (Deflate, as
//! `document.json`) in place of `document.json`, and saying so in `container.json`:
//! `{"content": "workspace", "format": "solidcraft-container/1"}`. The container's own checks
//! (budgets, entries, the ZIP directory) are the design container's, and the manifest's own rules
//! ([`Workspace::validate`]) and format ([`FORMAT_V1`]) are what reading and writing check. The
//! manifest holds no geometry: every member is a file of its own, so a workspace is a manifest, not
//! a package of bodies.
//!
//! A workspace is never read as a design or a drawing, nor either of those as a workspace:
//! [`super::drawing::file_kind`] tells them apart, and each reader refuses the others' file by
//! name. The format is strict — only [`FORMAT_V1`] is read; a file carrying any other format is
//! refused as unsupported, never migrated (the upgrade machinery is a later task).

use std::io::{Cursor, Read, Seek};

use solidcraft_workspace::{FORMAT_V1, MAX_MANIFEST_BYTES, Workspace};

use super::drawing::{FileKind, container_kind};
use super::{PackageReader, PackageWriter, VERSION, invalid, is_design_container};
use crate::{IoError, MAX_DESIGN_BYTES, Result};

/// The part a workspace container keeps its manifest in.
const WORKSPACE_PART: &str = "workspace.json";
/// What a workspace's `container.json` says it holds.
pub(super) const WORKSPACE_CONTENT: &str = "workspace";

/// The workspace as a container: the same bytes for the same workspace. The manifest's rules and
/// its format are checked before anything is written, so a file this build writes is one this build
/// reads back.
pub fn write_workspace(workspace: &Workspace) -> Result<Vec<u8>> {
    if workspace.format != FORMAT_V1 {
        return Err(invalid(format!("the workspace format `{}` is unsupported", workspace.format)));
    }
    workspace.validate().map_err(|e| invalid(e.to_string()))?;
    let mut writer = PackageWriter::new();
    let text = serde_json::to_vec(workspace).map_err(invalid)?;
    writer.part(WORKSPACE_PART, &text, true)?;
    let container = serde_json::json!({"format": VERSION, "content": WORKSPACE_CONTENT});
    writer.part("container.json", &serde_json::to_vec(&container).map_err(invalid)?, false)?;
    writer.finish()
}

/// Read a workspace's bytes: a container. A file that is not one of ours, or that holds another
/// kind of file, is refused by name.
pub fn read_workspace(bytes: &[u8]) -> Result<Workspace> {
    if bytes.len() > MAX_DESIGN_BYTES {
        return Err(IoError::Invalid("workspace file too large".into()));
    }
    if !is_design_container(bytes) {
        return Err(IoError::Invalid("this is not a workspace file: a workspace is a SolidCraft container".into()));
    }
    read_container(Cursor::new(bytes))
}

/// Read a workspace from disk (or the browser's files), a container through one seekable handle.
pub fn read_workspace_file(path: &str) -> Result<Workspace> {
    let mut source = super::open_regular_file(path)?;
    if !super::is_container_source(&mut source)? {
        return Err(IoError::Invalid("this is not a workspace file: a workspace is a SolidCraft container".into()));
    }
    read_container(source)
}

/// Save a workspace to `path` atomically, keeping the file it replaces as `<path>.bak`. A refusal
/// to write — a manifest that breaks its rules, or a file system that refuses the write — leaves the
/// previous file and its backup as they were.
pub fn save_workspace_file(path: &str, workspace: &Workspace) -> std::io::Result<()> {
    let bytes = write_workspace(workspace).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    crate::safe_write::write_atomic(std::path::Path::new(path), &bytes, true)
}

fn read_container<R: Read + Seek>(source: R) -> Result<Workspace> {
    let mut reader = PackageReader::new(source)?;
    match container_kind(&mut reader)? {
        FileKind::Workspace => {}
        FileKind::Design => return Err(IoError::Invalid("this file is a SolidCraft design, not a workspace".into())),
        FileKind::Drawing => return Err(IoError::Invalid("this file is a SolidCraft drawing, not a workspace".into())),
    }
    let bytes = reader.limited_part(WORKSPACE_PART, MAX_MANIFEST_BYTES)?;
    open_record(&bytes)
}

/// A manifest's bytes become a workspace: its format must be the one this build reads, and it must
/// keep the record's rules.
fn open_record(bytes: &[u8]) -> Result<Workspace> {
    let workspace: Workspace = serde_json::from_slice(bytes).map_err(invalid)?;
    if workspace.format != FORMAT_V1 {
        return Err(invalid(format!("the workspace format `{}` is unsupported: update SolidCraft to open it", workspace.format)));
    }
    workspace.validate().map_err(|e| invalid(e.to_string()))?;
    Ok(workspace)
}

#[cfg(test)]
#[path = "workspace_tests.rs"]
mod tests;
