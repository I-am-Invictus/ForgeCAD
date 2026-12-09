//! Ids for workspaces: the allocator, the workspace's own identity, and the text form ids take
//! in a file.
//!
//! - In memory a member id is a nonzero `u64`. 0 is never one (it stands for a design's root
//!   component). An [`IdSource`] gives them: splitmix64 from a seed, each draw checked against
//!   the ids in use and drawn again when it is one — the same scheme the document crate's ids
//!   use (`solidcraft_doc::ids`, which this crate cannot name: the workspace layer depends on
//!   the id machinery below `doc`, never on `doc` itself). [`IdSource::seeded`] gives the same
//!   ids for the same seed, for tests and replays; [`IdSource::from_entropy`] is what a run
//!   uses.
//! - In a file an id is 13 characters of Crockford's base32, lowercase, written by
//!   [`solidcraft_geom::ids::encode`] and read by [`solidcraft_geom::ids::decode`]; this module
//!   re-exports that form's serde integration, so a field holding an id says
//!   `#[serde(with = "crate::ids")]` exactly as a drawing's does.
//! - A workspace's own identity ([`new_workspace_id`]) is a saved string, minted like a design
//!   identity but kept by the manifest: one random run identity followed by a process-wide
//!   serial.

use std::collections::BTreeSet;
use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

pub use solidcraft_geom::ids::{ID_CHARS, decode, deserialize, encode, option, serialize};

use crate::{Result, WorkspaceError};

/// One 128-bit process epoch, shared by workspace identities.
fn process_epoch() -> &'static str {
    static RUN: OnceLock<String> = OnceLock::new();
    RUN.get_or_init(|| {
        let started = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let first = RandomState::new().hash_one(started);
        let second = RandomState::new().hash_one((started, first));
        format!("{first:016x}{second:016x}")
    })
}

/// A workspace identity: one random run identity followed by a process-wide serial, saved with
/// the manifest and kept across Save As and moves.
pub fn new_workspace_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!("{}-{}", process_epoch(), NEXT.fetch_add(1, Ordering::Relaxed))
}

/// splitmix64's step: odd, so the state passes every `u64` before it comes round again.
const GAMMA: u64 = 0x9e37_79b9_7f4a_7c15;

/// Gives member ids from a seed.
#[derive(Clone, Debug)]
pub struct IdSource {
    state: u64,
}

impl IdSource {
    /// The same ids for the same seed, for tests and replays.
    pub fn seeded(seed: u64) -> IdSource {
        IdSource { state: seed }
    }

    /// Ids another run gives only by chance: seeded from the standard library's hash keys (random
    /// where the platform gives it randomness), the time, and a count of sources made, so two
    /// sources made together differ.
    pub fn from_entropy() -> IdSource {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let nanos = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        IdSource::seeded(RandomState::new().hash_one((nanos, MADE.fetch_add(1, Ordering::Relaxed))))
    }

    /// Where the source stands: [`IdSource::seeded`] with it gives the ids this one gives next
    /// (a replay's start).
    pub fn seed(&self) -> u64 {
        self.state
    }

    /// The next id that isn't 0 and isn't `in_use`. A run never draws a number twice, so at most
    /// one draw per id in use, and one 0, come before a free one.
    pub fn next(&mut self, in_use: &BTreeSet<u64>) -> Result<u64> {
        for _ in 0..in_use.len().saturating_add(2) {
            let id = self.draw();
            if id != 0 && !in_use.contains(&id) {
                return Ok(id);
            }
        }
        Err(WorkspaceError::Invalid("no free id".into()))
    }

    /// splitmix64: its mixing is one-to-one, so a run never gives one number twice.
    fn draw(&mut self) -> u64 {
        self.state = self.state.wrapping_add(GAMMA);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> BTreeSet<u64> {
        BTreeSet::new()
    }

    /// Every id a source gives is written and read back as itself.
    #[test]
    fn a_sources_ids_are_written_and_read_back() {
        let mut source = IdSource::seeded(1);
        for _ in 0..10_000 {
            let id = source.next(&none()).unwrap();
            assert_eq!(decode(&encode(id)), Some(id), "{id:#x}");
        }
    }

    /// A seed gives the same ids every time (splitmix64's published first outputs for seed 0),
    /// and a run never gives one twice.
    #[test]
    fn a_seeded_source_repeats_its_ids_and_never_gives_one_twice() {
        let mut zero = IdSource::seeded(0);
        assert_eq!([zero.draw(), zero.draw(), zero.draw()], [0xe220_a839_7b1d_cdaf, 0x6e78_9e6a_a1b9_65f4, 0x06c4_5d18_8009_454f]);
        let run = |seed| {
            let mut source = IdSource::seeded(seed);
            (0..10_000).map(|_| source.next(&none()).unwrap()).collect::<Vec<_>>()
        };
        assert_eq!(run(7), run(7));
        assert_ne!(run(7), run(8));
        assert_eq!(run(7).into_iter().collect::<BTreeSet<_>>().len(), 10_000);
    }

    /// A draw that is in use, or 0, is drawn again: a run never reuses an id it has given.
    #[test]
    fn a_taken_id_or_0_is_drawn_again() {
        let mut seven = IdSource::seeded(7);
        let made: Vec<u64> = (0..101).map(|_| seven.draw()).collect();
        let in_use: BTreeSet<u64> = made.iter().take(100).copied().collect();
        assert_eq!(IdSource::seeded(7).next(&in_use).unwrap(), made[100]);
    }

    /// Two sources made together still give different ids.
    #[test]
    fn sources_from_entropy_differ() {
        let (mut a, mut b) = (IdSource::from_entropy(), IdSource::from_entropy());
        assert_ne!(a.next(&none()).unwrap(), b.next(&none()).unwrap());
    }

    /// A workspace identity is one random run identity and a serial: unique per call, shaped as
    /// 32 hex characters, a `-`, then a decimal counter.
    #[test]
    fn workspace_identities_are_unique_and_shaped() {
        let first = new_workspace_id();
        let second = new_workspace_id();
        assert_ne!(first, second);
        for id in [first, second] {
            let (epoch, serial) = id.split_once('-').unwrap();
            assert_eq!(epoch.len(), 32, "{id}");
            assert!(epoch.bytes().all(|byte| byte.is_ascii_hexdigit()), "{id}");
            assert!(serial.parse::<u64>().is_ok(), "{id}");
        }
    }
}
