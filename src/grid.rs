//! Deterministic table grids: the cells a ruled table draws, derived from
//! the page's vector rules (or, for rule-light tables, from text geometry).
//!
//! This is a layout fact the translation layer owns: the write path reflows
//! each multi-line cell as one unit inside its box, so cell geometry and the
//! cell's row/column position travel with the TransDoc instead of being
//! rebuilt from the legacy paragraph stream.

use serde::{Deserialize, Serialize};
use torcular_layout::{Coord, PageRules, Rect, MICRO_POINTS_PER_POINT};

fn one() -> u32 {
    1
}

/// One detected cell: its box in page micro-points plus its grid position.
///
/// A rule-derived grid cannot infer merges, so the spans default to 1; a
/// structure model that knows merged cells overwrites them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridCell {
    pub left: Coord,
    pub bottom: Coord,
    pub right: Coord,
    pub top: Coord,
    /// Row index inside the grid, top to bottom (0 = topmost band).
    #[serde(default)]
    pub row: u32,
    /// Column index inside the grid, left to right.
    #[serde(default)]
    pub column: u32,
    #[serde(default = "one")]
    pub row_span: u32,
    #[serde(default = "one")]
    pub col_span: u32,
    /// The cell belongs to a header row.
    #[serde(default)]
    pub header: bool,
}

impl Default for GridCell {
    fn default() -> Self {
        Self {
            left: 0,
            bottom: 0,
            right: 0,
            top: 0,
            row: 0,
            column: 0,
            row_span: 1,
            col_span: 1,
            header: false,
        }
    }
}

impl GridCell {
    #[must_use]
    pub fn contains_y(&self, y: Coord) -> bool {
        y >= self.bottom && y <= self.top
    }

    #[must_use]
    pub fn as_rect(&self) -> Rect {
        Rect {
            left: self.left,
            bottom: self.bottom,
            right: self.right,
            top: self.top,
        }
    }

    #[must_use]
    pub fn width(&self) -> Coord {
        (self.right - self.left).max(0)
    }

    /// The cell box in points.
    #[must_use]
    pub fn rect_pt(&self) -> [f64; 4] {
        const PT: f64 = MICRO_POINTS_PER_POINT as f64;
        [
            self.left as f64 / PT,
            self.bottom as f64 / PT,
            self.right as f64 / PT,
            self.top as f64 / PT,
        ]
    }
}

/// The legacy name for a grid cell; kept so the structure-model import path
/// (SLANet/JSON) and older call sites keep compiling.
pub type CellBox = GridCell;

/// One detected table: the region the structure model saw plus its cells,
/// in page micro-points.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TableGrid {
    pub region: Rect,
    pub cells: Vec<GridCell>,
}

impl TableGrid {
    /// Fill in row/column indices from the cell geometry.  Rule-derived grids
    /// already carry them; this is for structure-model imports whose JSON has
    /// boxes but no grid positions.
    pub fn index_cells(&mut self) {
        const TOL: Coord = MICRO_POINTS_PER_POINT;
        let mut tops: Vec<Coord> = self.cells.iter().map(|cell| cell.top).collect();
        tops.sort_unstable_by(|a, b| b.cmp(a));
        tops.dedup_by(|a, b| (*a - *b).abs() <= TOL);
        let mut lefts: Vec<Coord> = self.cells.iter().map(|cell| cell.left).collect();
        lefts.sort_unstable();
        lefts.dedup_by(|a, b| (*a - *b).abs() <= TOL);
        for cell in &mut self.cells {
            cell.row = tops
                .iter()
                .position(|top| (top - cell.top).abs() <= TOL)
                .unwrap_or(0) as u32;
            cell.column = lefts
                .iter()
                .position(|left| (left - cell.left).abs() <= TOL)
                .unwrap_or(0) as u32;
        }
    }
}

/// Derives a deterministic cell grid for a region from the page's vector
/// rules: cluster horizontal and vertical rules that cross the region into
/// distinct lines, then cell = rectangle between consecutive lines.  Returns
/// `None` unless the region carries at least a 2x2 grid of ≥4 cells — a
/// single rule is decoration, not a table.
#[must_use]
pub fn grid_from_rules(region: Rect, rules: &PageRules) -> Option<TableGrid> {
    const PT: Coord = MICRO_POINTS_PER_POINT;
    let tol: Coord = PT / 2;
    let width = region.right - region.left;
    let height = region.top - region.bottom;
    if width <= 0 || height <= 0 {
        return None;
    }
    let mut xs: Vec<Coord> = Vec::new();
    let mut ys: Vec<Coord> = Vec::new();
    for &(x0, x1, y) in &rules.horizontal {
        if y < region.bottom - tol || y > region.top + tol {
            continue;
        }
        let overlap = x1.min(region.right) - x0.max(region.left);
        if overlap * 5 < width * 2 {
            continue;
        }
        ys.push(y);
    }
    for &(y0, y1, x) in &rules.vertical {
        if x < region.left - tol || x > region.right + tol {
            continue;
        }
        let overlap = y1.min(region.top) - y0.max(region.bottom);
        if overlap * 5 < height * 2 {
            continue;
        }
        xs.push(x);
    }
    if xs.len() < 2 || ys.len() < 2 {
        return None;
    }
    // Cluster near-duplicate lines (double-drawn rules, 2-px borders).
    let cluster = |values: &mut Vec<Coord>| -> Vec<Coord> {
        values.sort_unstable();
        let mut out: Vec<Coord> = Vec::new();
        for value in values.iter().copied() {
            match out.last_mut() {
                Some(last) if value - *last <= PT => {
                    *last = (*last + value) / 2;
                }
                _ => out.push(value),
            }
        }
        out
    };
    let xs = cluster(&mut xs);
    let ys = cluster(&mut ys);
    if xs.len() < 2 || ys.len() < 2 {
        return None;
    }
    let min_band: Coord = PT; // 1 pt
                              // ys is ascending (bottom to top); the topmost band is row 0.
    let rows = ys.len() - 1;
    let mut cells: Vec<GridCell> = Vec::new();
    for (column, pair) in xs.windows(2).enumerate() {
        let (left, right) = (pair[0], pair[1]);
        if right - left < min_band {
            continue;
        }
        for (band, row) in ys.windows(2).enumerate() {
            let (bottom, top) = (row[0], row[1]);
            if top - bottom < min_band {
                continue;
            }
            cells.push(GridCell {
                left,
                bottom,
                right,
                top,
                row: (rows - 1 - band) as u32,
                column: column as u32,
                row_span: 1,
                col_span: 1,
                header: false,
            });
        }
    }
    if cells.len() < 4 {
        return None;
    }
    Some(TableGrid {
        region: Rect {
            left: xs[0],
            bottom: ys[0],
            right: *xs.last().expect("non-empty"),
            top: *ys.last().expect("non-empty"),
        },
        cells,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use torcular_layout::PageRules;

    const M: Coord = MICRO_POINTS_PER_POINT;
    const PT: Coord = MICRO_POINTS_PER_POINT;

    #[test]
    fn rule_grid_assigns_row_and_column_positions() {
        // A 2x2 table: outer border 0..100 x 0..40 plus one inner line each way.
        let rules = PageRules {
            horizontal: vec![(0, 100 * M, 0), (0, 100 * M, 20 * M), (0, 100 * M, 40 * M)],
            vertical: vec![(0, 40 * M, 0), (0, 40 * M, 50 * M), (0, 40 * M, 100 * M)],
        };
        let grid = grid_from_rules(Rect::new(0, 0, 100 * M, 40 * M), &rules).expect("2x2 grid");
        assert_eq!(grid.cells.len(), 4);
        let mut positions: Vec<(u32, u32)> = grid
            .cells
            .iter()
            .map(|cell| (cell.row, cell.column))
            .collect();
        positions.sort_unstable();
        assert_eq!(positions, vec![(0, 0), (0, 1), (1, 0), (1, 1)]);
        assert!(grid
            .cells
            .iter()
            .all(|cell| cell.row_span == 1 && cell.col_span == 1));
        // Row 0 is the topmost band.
        let top_left = grid
            .cells
            .iter()
            .find(|cell| cell.row == 0 && cell.column == 0)
            .expect("top-left");
        assert_eq!((top_left.bottom, top_left.top), (20 * PT, 40 * PT));
    }

    #[test]
    fn imported_cells_get_row_and_column_from_geometry() {
        let mut grid = TableGrid {
            region: Rect::new(0, 0, 100 * M, 40 * M),
            cells: vec![
                GridCell {
                    left: 0,
                    bottom: 20 * M,
                    right: 50 * M,
                    top: 40 * M,
                    ..GridCell::default()
                },
                GridCell {
                    left: 50 * M,
                    bottom: 20 * M,
                    right: 100 * M,
                    top: 40 * M,
                    ..GridCell::default()
                },
                GridCell {
                    left: 0,
                    bottom: 0,
                    right: 50 * M,
                    top: 20 * M,
                    ..GridCell::default()
                },
            ],
        };
        grid.index_cells();
        let mut positions: Vec<(u32, u32)> = grid
            .cells
            .iter()
            .map(|cell| (cell.row, cell.column))
            .collect();
        positions.sort_unstable();
        assert_eq!(positions, vec![(0, 0), (0, 1), (1, 0)]);
    }
}
