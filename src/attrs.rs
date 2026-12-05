//! Shared extension attributes for visual regions and semantic nodes.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Attrs {
    pub id: String,
    pub classes: Vec<String>,
    pub key_values: Vec<(String, String)>,
}

impl Attrs {
    #[must_use]
    pub fn new(id: impl Into<String>, classes: Vec<String>) -> Self {
        Self {
            id: id.into(),
            classes,
            key_values: Vec::new(),
        }
    }

    pub fn insert(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.key_values.push((key.into(), value.into()));
    }

    #[must_use]
    pub fn has_class(&self, class: &str) -> bool {
        self.classes.iter().any(|item| item == class)
    }

    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.key_values
            .iter()
            .find(|(item, _)| item == key)
            .map(|(_, value)| value.as_str())
    }
}
