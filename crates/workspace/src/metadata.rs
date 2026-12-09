//! A workspace's properties: the same free-form shape designs keep (#1015), kept here so the
//! workspace layer stays independent of the document crate.
//!
//! The map is stored as is: a workspace holds no model data, so keeping what a file says — well
//! known keys (`project`, `author`, …) and another tool's reverse-DNS keys alike — can never
//! leave stale model behind. Reading never validates contents; the manifest's size bound (the
//! reader's, [`crate::MAX_MANIFEST_BYTES`]) is what keeps a hostile file's metadata bounded.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A workspace's `metadata` object: properties and other tools' data, kept as they are.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Metadata(pub Map<String, Value>);

impl Metadata {
    /// Whether the workspace holds no properties.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Properties round trip exactly, well known and namespaced keys alike, kept as they are.
    #[test]
    fn properties_round_trip_and_keep_unknown_keys() {
        let mut map = Map::new();
        map.insert("project".into(), json!("Bracket"));
        map.insert("com.example.tool".into(), json!({ "rows": [1, 2, 3] }));
        let metadata = Metadata(map);
        let text = serde_json::to_string(&metadata).unwrap();
        assert_eq!(serde_json::from_str::<Metadata>(&text).unwrap(), metadata);
    }

    /// No properties is empty, and empty is the default.
    #[test]
    fn empty_is_the_default() {
        assert!(Metadata::default().is_empty());
        assert!(Metadata(Map::new()).is_empty());
    }

    /// Metadata that is not an object is refused, never guessed.
    #[test]
    fn metadata_that_is_not_an_object_is_refused() {
        for text in ["42", "null", "[]", "\"project\""] {
            assert!(serde_json::from_str::<Metadata>(text).is_err(), "{text}");
        }
    }
}
