//! SolidCraft workspaces: the manifest that groups a project's designs and drawings.
//!
//! A workspace is the product's "Document" (milestone M2, `docs/product/ROADMAP.md`): one
//! manifest file naming the Part Studios, assemblies and drawings of one project. It is a
//! **manifest, not a container**: every member is an ordinary SolidCraft file that saves,
//! autosaves, recovers and opens on its own, and the workspace holds no geometry and never
//! rewrites a member. The design this crate implements is `WORKSPACE_ARCHITECTURE.md` §3.2–3.4.
//!
//! - [`Workspace`] is the manifest: a saved identity, a name, the members in display order, the
//!   member shown last, and the free-form properties designs keep.
//! - [`Member`] is one file the workspace groups: a stable random `u64` id, a
//!   [`MemberKind`], a display name and the member's file path.
//! - [`MemberKind`] is the three kinds a member can be: a Part Studio (`.sc`), an assembly
//!   (`.scasm`) or a drawing (`.scdwg`).
//!
//! Ids follow the scheme every SolidCraft file already uses ([`ids`]): in memory a member id is a
//! nonzero `u64` from an [`ids::IdSource`], and in a file it is 13 characters of Crockford's
//! base32 (`solidcraft_geom::ids`), so an id survives a round trip exactly and stays readable by
//! JSON clients that cannot hold a `u64`.
//!
//! Paths follow the `DesignLink` convention exactly: a member's path is whole in memory and
//! relative to the workspace file's folder (with `/` separators) in a saved manifest, and a Save
//! As rebases them by the one rule every link already follows. That rebasing lives with the
//! commands that write files (milestone M2 phase 1A-T4), not here: this crate holds the data
//! model, its rules ([`Workspace::validate`]) and its limits.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

pub mod ids;
pub mod metadata;
pub mod workspace;

pub use metadata::Metadata;
pub use workspace::{FORMAT_V1, MAX_MANIFEST_BYTES, MAX_MEMBERS, MAX_NAME_BYTES, Member, MemberKind, Workspace};

/// What makes a workspace unusable: a rule [`Workspace::validate`] or a member addition refused.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum WorkspaceError {
    /// The record breaks one of the crate's rules, said in the refusal.
    #[error("{0}")]
    Invalid(String),
}

/// This crate's results.
pub type Result<T> = std::result::Result<T, WorkspaceError>;
