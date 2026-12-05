//! A neutral placement shared by the typeset and write-back layers.
//!
//! A translation unit carries the source text and constraints; the typeset
//! pass turns its lines into these placements, and the writer paints them.
//! Keeping the type here avoids a write -> typeset dependency.

use serde::{Deserialize, Serialize};

use crate::translate::UnitId;

/// One painted line, in page points with a y-up baseline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LinePlacement {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub size: f32,
}

/// A unit's placement: a fallback anchor plus the typeset lines, when known.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UnitPlacement {
    pub unit: UnitId,
    pub page: u32,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    #[serde(default)]
    pub lines: Vec<LinePlacement>,
}

impl UnitPlacement {
    #[must_use]
    pub fn fallback(unit: UnitId, page: u32, x: f32, y: f32, size: f32) -> Self {
        Self {
            unit,
            page,
            x,
            y,
            size,
            lines: Vec::new(),
        }
    }
}
