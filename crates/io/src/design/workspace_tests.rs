//! Tests for the `.scwks` workspace container: round trips, detection, the refusals that keep a
//! workspace from opening as another kind of file, the corrupted manifests and formats, and the
//! atomic save with its backup.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;

use solidcraft_doc::ids::IdSource as DocIdSource;
use solidcraft_doc::{Document, drawing::Drawing};
use solidcraft_geom::drawing_sheet::{self, DrawingBorderProfile, Orientation, PaperSize};
use solidcraft_workspace::MemberKind;
use solidcraft_workspace::ids::IdSource;

use super::*;
use crate::{WORKSPACE_EXT, file_kind, is_workspace_path, read_design, read_drawing, write_design_container, write_drawing_container};

/// A workspace of one Part Studio, an assembly and a drawing: the first two have files, the drawing
/// does not yet, and the assembly is the member shown last.
fn filled() -> Workspace {
    let mut workspace = Workspace::new("Bracket project").unwrap();
    let mut source = IdSource::seeded(42);
    workspace.add_member(&mut source, MemberKind::PartStudio, "Bracket", Some("bracket.sc")).unwrap();
    let assembly = workspace.add_member(&mut source, MemberKind::Assembly, "Frame", Some("frame.scasm")).unwrap();
    workspace.add_member(&mut source, MemberKind::Drawing, "Sheet 1", None).unwrap();
    workspace.active = Some(assembly);
    workspace
}

/// A container's parts by name.
fn parts(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut entry = zip.by_index(i).unwrap();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            (entry.name().unwrap().into_owned(), bytes)
        })
        .collect()
}

/// A container of these parts, as a hostile or older tool might write it.
fn container(parts: &BTreeMap<String, Vec<u8>>) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in parts {
        zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// A design container, to check a workspace is never read as one.
fn design_bytes() -> Vec<u8> {
    write_design_container(&Document::new("Plate")).unwrap()
}

/// A drawing container, to check a workspace is never read as one.
fn drawing_bytes() -> Vec<u8> {
    let paper = drawing_sheet::Sheet::standard(PaperSize::A3, Orientation::Landscape);
    let taken: BTreeSet<u64> = BTreeSet::new();
    let mut ids = DocIdSource::seeded(3890);
    let drawing = Drawing::new("Sheet", "en-GB", "Sheet 1", paper, Some(DrawingBorderProfile::iso()), &taken, &mut ids).unwrap();
    write_drawing_container(&drawing).unwrap()
}

/// The manifest of a written workspace, with one part of it replaced.
fn with_manifest(change: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
    let mut inside = parts(&write_workspace(&filled()).unwrap());
    let mut manifest: serde_json::Value = serde_json::from_slice(&inside["workspace.json"]).unwrap();
    change(&mut manifest);
    inside.insert("workspace.json".to_string(), serde_json::to_vec(&manifest).unwrap());
    container(&inside)
}

/// An empty workspace round-trips through its container byte for byte.
#[test]
fn an_empty_workspace_round_trips() {
    let workspace = Workspace::new("Empty").unwrap();
    let bytes = write_workspace(&workspace).unwrap();
    let read = read_workspace(&bytes).unwrap();
    assert_eq!(read, workspace);
    assert_eq!(write_workspace(&read).unwrap(), bytes, "save, open, save: the same bytes");
}

/// A workspace of every member kind round-trips: ids, kinds, names, paths and the active member kept
/// exactly, and the same bytes again.
#[test]
fn a_full_workspace_round_trips() {
    let workspace = filled();
    let bytes = write_workspace(&workspace).unwrap();
    let read = read_workspace(&bytes).unwrap();
    assert_eq!(read, workspace);
    assert_eq!(write_workspace(&read).unwrap(), bytes, "save, open, save: the same bytes");
}

/// The container is a design container holding `workspace.json` and saying `workspace` in
/// `container.json`; the manifest carries the workspace format and its member ids as base32 text.
#[test]
fn the_container_carries_the_manifest_and_says_workspace() {
    let bytes = write_workspace(&filled()).unwrap();
    let inside = parts(&bytes);
    assert!(inside.contains_key("workspace.json"), "the manifest is a part of its own");
    assert!(inside.contains_key("container.json"));
    let container: serde_json::Value = serde_json::from_slice(&inside["container.json"]).unwrap();
    assert_eq!(container["format"], "solidcraft-container/1", "the container's own schema, shared with designs and drawings");
    assert_eq!(container["content"], "workspace");
    let manifest: serde_json::Value = serde_json::from_slice(&inside["workspace.json"]).unwrap();
    assert_eq!(manifest["format"], FORMAT_V1);
    assert!(manifest.get("format_pending").is_none_or(serde_json::Value::is_null), "an empty pending list is not saved");
    for member in manifest["members"].as_array().unwrap() {
        let id = member["id"].as_str().unwrap_or_else(|| panic!("a member id is text, not a JSON number"));
        assert_eq!(id.len(), 13, "{id}");
    }
}

/// `file_kind` tells a workspace, a design and a drawing apart.
#[test]
fn file_kind_tells_workspaces_designs_and_drawings_apart() {
    assert_eq!(file_kind(&write_workspace(&filled()).unwrap()).unwrap(), FileKind::Workspace);
    assert_eq!(file_kind(&design_bytes()).unwrap(), FileKind::Design);
    assert_eq!(file_kind(&drawing_bytes()).unwrap(), FileKind::Drawing);
}

/// A design reader refuses a workspace, by name.
#[test]
fn a_design_reader_refuses_a_workspace() {
    let error = read_design(&write_workspace(&filled()).unwrap()).unwrap_err().to_string();
    assert!(error.contains("workspace"), "{error}");
    assert!(error.contains("not a design"), "{error}");
}

/// A drawing reader refuses a workspace, by name.
#[test]
fn a_drawing_reader_refuses_a_workspace() {
    let error = read_drawing(&write_workspace(&filled()).unwrap()).unwrap_err().to_string();
    assert!(error.contains("workspace"), "{error}");
    assert!(error.contains("not a drawing"), "{error}");
}

/// A workspace reader refuses a design and a drawing, by name.
#[test]
fn a_workspace_reader_refuses_designs_and_drawings() {
    let design = read_workspace(&design_bytes()).unwrap_err().to_string();
    assert!(design.contains("design"), "{design}");
    assert!(design.contains("not a workspace"), "{design}");
    let drawing = read_workspace(&drawing_bytes()).unwrap_err().to_string();
    assert!(drawing.contains("drawing"), "{drawing}");
    assert!(drawing.contains("not a workspace"), "{drawing}");
}

/// A workspace that breaks the record's rules is refused before any bytes are written.
#[test]
fn an_invalid_workspace_is_refused_before_writing() {
    let mut workspace = filled();
    workspace.members[0].id = 0;
    let error = write_workspace(&workspace).unwrap_err().to_string();
    assert!(error.contains("id"), "{error}");
}

/// A manifest carrying any other workspace format is refused as unsupported, never migrated.
#[test]
fn another_format_is_refused() {
    for format in ["solidcraft-workspace/2", "solidcraft-workspace/0", "something-else/1"] {
        let bytes = with_manifest(|manifest| manifest["format"] = serde_json::json!(format));
        let error = read_workspace(&bytes).unwrap_err().to_string();
        assert!(error.contains("unsupported"), "{format}: {error}");
    }
}

/// A truncated workspace is refused, never a panic.
#[test]
fn a_truncated_workspace_is_refused() {
    let bytes = write_workspace(&filled()).unwrap();
    assert!(read_workspace(&bytes[..bytes.len() / 2]).is_err());
    assert!(read_workspace(b"").is_err());
    assert!(read_workspace(b"not a container at all").is_err());
}

/// A manifest with a field this build does not know is refused.
#[test]
fn an_unknown_manifest_field_is_refused() {
    let bytes = with_manifest(|manifest| manifest["unexpected"] = serde_json::json!(true));
    let error = read_workspace(&bytes).unwrap_err().to_string();
    assert!(error.contains("unexpected") || error.contains("unknown"), "{error}");
}

/// Two members with the same id are refused.
#[test]
fn a_duplicate_member_id_is_refused() {
    let bytes = with_manifest(|manifest| {
        let first = manifest["members"][0]["id"].clone();
        manifest["members"][1]["id"] = first;
    });
    let error = read_workspace(&bytes).unwrap_err().to_string();
    assert!(error.contains("id"), "{error}");
}

/// An archive entry that climbs out of the container is refused.
#[test]
fn a_traversal_entry_is_refused() {
    let mut inside = parts(&write_workspace(&filled()).unwrap());
    inside.insert("../evil".to_string(), b"not a part".to_vec());
    let error = read_workspace(&container(&inside)).unwrap_err().to_string();
    assert!(error.contains("invalid") || error.contains("entry"), "{error}");
}

/// `.scwks` names a workspace file, any case, and nothing else does.
#[test]
fn a_workspace_path_is_recognised() {
    assert_eq!(WORKSPACE_EXT, "scwks");
    assert!(is_workspace_path("project.scwks"));
    assert!(is_workspace_path("project.SCWKS"));
    assert!(!is_workspace_path("project.sc"));
    assert!(!is_workspace_path("project.scdwg"));
    assert!(!is_workspace_path("project.json"));
}

/// A workspace reads back from a file through one handle.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_workspace_file_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("project.scwks");
    let workspace = filled();
    std::fs::write(&path, write_workspace(&workspace).unwrap()).unwrap();
    assert_eq!(read_workspace_file(path.to_str().unwrap()).unwrap(), workspace);
    // A design or a drawing file is refused by name, not read as a workspace.
    let design = dir.path().join("plate.sc");
    std::fs::write(&design, design_bytes()).unwrap();
    assert!(read_workspace_file(design.to_str().unwrap()).is_err());
}

/// A saved workspace reads back from disk, and replacing it keeps the previous file as `.bak`.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_saved_workspace_round_trips_and_keeps_a_backup() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("project.scwks");
    let path_str = path.to_str().unwrap();
    let first = Workspace::new("First").unwrap();
    save_workspace_file(path_str, &first).unwrap();
    assert!(!crate::safe_write::backup_path(&path).exists(), "nothing to back up the first time");
    let second = filled();
    save_workspace_file(path_str, &second).unwrap();
    assert_eq!(read_workspace_file(path_str).unwrap(), second, "the file holds the last save");
    let backup = crate::safe_write::backup_path(&path);
    assert_eq!(read_workspace(&std::fs::read(&backup).unwrap()).unwrap(), first, "the backup holds the first save");
}

/// A save the manifest refuses leaves the file and its backup exactly as they were.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_refused_save_leaves_the_file_and_backup_alone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("project.scwks");
    let path_str = path.to_str().unwrap();
    let first = Workspace::new("First").unwrap();
    save_workspace_file(path_str, &first).unwrap();
    let second = filled();
    save_workspace_file(path_str, &second).unwrap();
    let mut refused = filled();
    refused.name = String::new();
    assert!(save_workspace_file(path_str, &refused).is_err(), "a manifest that breaks its rules is refused");
    assert_eq!(read_workspace_file(path_str).unwrap(), second, "the file is untouched");
    let backup = crate::safe_write::backup_path(&path);
    assert_eq!(read_workspace(&std::fs::read(&backup).unwrap()).unwrap(), first, "the backup is untouched");
}

/// The folder the committed `.scwks` fixtures live in, at the repository root beside `crates/`.
#[cfg(not(target_arch = "wasm32"))]
fn fixtures_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/workspace/manifests")
}

/// Write `bytes` as `name` in the fixtures folder, after checking the reader's answer: a fixture meant
/// to open must open, and one meant to be refused must be refused.
#[cfg(not(target_arch = "wasm32"))]
fn emit_fixture(dir: &std::path::Path, name: &str, bytes: &[u8], refuses: bool) {
    let opened = read_workspace(bytes);
    if refuses {
        assert!(opened.is_err(), "{name} must be refused");
    } else {
        assert!(opened.is_ok(), "{name} must open: {}", opened.err().unwrap());
    }
    std::fs::write(dir.join(format!("{name}.scwks")), bytes).unwrap();
}

/// Write the committed fixtures of `tests/workspace/manifests/` (milestone M2 phase 1A-T2). Run it
/// once — `cargo test -p solidcraft-io --lib generate_the_committed_workspace_fixtures -- --ignored` —
/// and commit what it writes. These are class-2 fixtures (tests/workspace/README.md): written by the
/// build that introduced the format and never regenerated by a newer one, so this is ignored and
/// never runs in CI.
#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "writes the committed fixtures in tests/workspace/manifests/; run once, never in CI"]
fn generate_the_committed_workspace_fixtures() {
    let dir = fixtures_dir();
    std::fs::create_dir_all(&dir).unwrap();

    let minimal = Workspace::new("Empty project").unwrap();
    let minimal_bytes = write_workspace(&minimal).unwrap();
    assert_eq!(read_workspace(&minimal_bytes).unwrap(), minimal, "minimal round-trips");
    emit_fixture(&dir, "minimal", &minimal_bytes, false);

    let full = filled();
    let full_bytes = write_workspace(&full).unwrap();
    assert_eq!(read_workspace(&full_bytes).unwrap(), full, "full round-trips");
    emit_fixture(&dir, "full", &full_bytes, false);

    emit_fixture(&dir, "corrupt-truncated", &full_bytes[..full_bytes.len() / 2], true);
    emit_fixture(&dir, "corrupt-unknown-field", &with_manifest(|manifest| manifest["unexpected"] = serde_json::json!(true)), true);
    emit_fixture(
        &dir,
        "corrupt-duplicate-id",
        &with_manifest(|manifest| {
            let first = manifest["members"][0]["id"].clone();
            manifest["members"][1]["id"] = first;
        }),
        true,
    );
    let mut inside = parts(&full_bytes);
    inside.insert("../evil".to_string(), b"not a part".to_vec());
    emit_fixture(&dir, "corrupt-traversal", &container(&inside), true);
}

/// The committed fixtures open with this build's reader and the corrupted ones are refused: the
/// class-2 guarantee that a later build opens what the 1A-T2 build wrote. Skipped when the fixture
/// folder is not in this tree (a packaged build).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_committed_fixtures_open_and_the_corrupt_ones_are_refused() {
    let dir = fixtures_dir();
    if !dir.is_dir() {
        return;
    }
    let minimal = read_workspace(&std::fs::read(dir.join("minimal.scwks")).unwrap()).unwrap();
    assert_eq!(minimal.members.len(), 0, "minimal is an empty workspace");
    let full = read_workspace(&std::fs::read(dir.join("full.scwks")).unwrap()).unwrap();
    assert_eq!(
        full.members.iter().map(|member| member.kind).collect::<Vec<_>>(),
        [MemberKind::PartStudio, MemberKind::Assembly, MemberKind::Drawing],
        "full has one member of each kind"
    );
    assert_eq!(full.members[0].name, "Bracket");
    assert_eq!(full.members[0].path.as_deref(), Some("bracket.sc"));
    assert_eq!(full.members[2].path, None, "the drawing has no file yet");
    assert!(full.active.is_some(), "the active member is kept");
    for name in ["corrupt-truncated", "corrupt-unknown-field", "corrupt-duplicate-id", "corrupt-traversal"] {
        let bytes = std::fs::read(dir.join(format!("{name}.scwks"))).unwrap();
        assert!(read_workspace(&bytes).is_err(), "{name} must be refused");
    }
}
