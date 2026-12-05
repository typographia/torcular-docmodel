//! External layout analysis: the seam that lets a detector's results
//! (PP-Structure / PP-OCR, SLANet, a human, ...) feed the translation pass.
//!
//! The format is deliberately neutral and small: page boxes in PDF points
//! (origin bottom-left, the document's user space), a label per region and
//! optional table cells.  An adapter for a concrete detector only has to
//! emit this JSON.  Coordinates from image-space detectors must be mapped
//! to page points (including the y flip) before import.

use serde::{Deserialize, Serialize};

use crate::grid::TableGrid;
use crate::source::{SemClass, SourcePage};
use torcular_layout::{Coord, MICRO_POINTS_PER_POINT};

/// A whole-document analysis result.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LayoutAnalysis {
    #[serde(default)]
    pub pages: Vec<AnalyzedPage>,
}

/// One analyzed page.  The optional page field is the 1-based PDF page
/// number; when absent the page's position in the list (1-based) is used.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AnalyzedPage {
    #[serde(default)]
    pub page: Option<u32>,
    #[serde(default)]
    pub regions: Vec<AnalyzedRegion>,
    #[serde(default)]
    pub tables: Vec<AnalyzedTable>,
}

/// One labeled region: a detector's text/title/figure/... box.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnalyzedRegion {
    pub label: String,
    /// [left, bottom, right, top] in PDF points.
    pub bbox: [f64; 4],
    /// Reading order (lower first); optional.
    #[serde(default)]
    pub order: Option<u32>,
}

/// One detected table and its cells.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AnalyzedTable {
    pub bbox: [f64; 4],
    #[serde(default)]
    pub cells: Vec<AnalyzedCell>,
}

/// One table cell.  Row/column may be omitted; they are then derived from
/// the cell geometry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnalyzedCell {
    pub bbox: [f64; 4],
    #[serde(default)]
    pub row: Option<u32>,
    #[serde(default)]
    pub column: Option<u32>,
    #[serde(default = "one")]
    pub row_span: u32,
    #[serde(default = "one")]
    pub col_span: u32,
    #[serde(default)]
    pub header: bool,
}

fn one() -> u32 {
    1
}

impl LayoutAnalysis {
    /// The analysis for a 1-based page number, if any.
    #[must_use]
    pub fn page(&self, page: u32) -> Option<&AnalyzedPage> {
        self.pages
            .iter()
            .enumerate()
            .find(|(index, analyzed)| analyzed.page.unwrap_or(*index as u32 + 1) == page)
            .map(|(_, analyzed)| analyzed)
    }
}

impl AnalyzedPage {
    /// Convert the analyzed tables into grids (PDF points -> micro-points).
    #[must_use]
    pub fn table_grids(&self) -> Vec<TableGrid> {
        self.tables
            .iter()
            .filter_map(analyzed_table_grid)
            .collect()
    }

    /// Override the source paragraphs' classes from the region labels and,
    /// when the analysis carries a reading order, reorder the paragraphs
    /// (and their lines) accordingly.
    pub fn apply(&self, page: &mut SourcePage) {
        for paragraph in &mut page.paragraphs {
            let mut best: Option<(f64, SemClass)> = None;
            let bbox = paragraph_bbox_pt(paragraph);
            let center = [
                (bbox[0] + bbox[2]) / 2.0,
                (bbox[1] + bbox[3]) / 2.0,
            ];
            for region in &self.regions {
                let Some(class) = class_for_label(&region.label) else {
                    continue;
                };
                let overlap = bbox_overlap(&region.bbox, &bbox);
                let inside = center[0] >= region.bbox[0]
                    && center[0] <= region.bbox[2]
                    && center[1] >= region.bbox[1]
                    && center[1] <= region.bbox[3];
                let score = if inside { 1.0 } else { overlap };
                if score > 0.0 && best.is_none_or(|(best_score, _)| score > best_score) {
                    best = Some((score, class));
                }
            }
            if let Some((_, class)) = best {
                if paragraph.class != SemClass::TableCell {
                    paragraph.class = class;
                }
            }
        }
        self.apply_reading_order(page);
    }

    fn apply_reading_order(&self, page: &mut SourcePage) {
        if !self.regions.iter().any(|region| region.order.is_some()) {
            return;
        }
        let order_of = |paragraph: &crate::source::SourceParagraph| -> u32 {
            let bbox = paragraph_bbox_pt(paragraph);
            self.regions
                .iter()
                .filter(|region| bbox_overlap(&region.bbox, &bbox) > 0.5)
                .filter_map(|region| region.order)
                .min()
                .unwrap_or(u32::MAX)
        };
        let mut indices: Vec<usize> = (0..page.paragraphs.len()).collect();
        indices.sort_by_key(|index| order_of(&page.paragraphs[*index]));
        if indices.windows(2).all(|pair| pair[0] < pair[1]) {
            return;
        }
        let paragraphs: Vec<_> = indices.iter().map(|i| page.paragraphs[*i].clone()).collect();
        let lines: Vec<_> = indices.iter().map(|i| page.lines[*i].clone()).collect();
        page.paragraphs = paragraphs;
        page.lines = lines;
    }
}

/// Map a detector label to a source class.  Unknown labels and pure table
/// regions (handled by the cell split) return None.
#[must_use]
pub fn class_for_label(label: &str) -> Option<SemClass> {
    let label = label.trim().to_ascii_lowercase().replace(['-', ' '], "_");
    match label.as_str() {
        "text" | "plain_text" | "paragraph" | "abstract" | "content" | "text_block" => {
            Some(SemClass::Body)
        }
        "title" | "doc_title" | "paragraph_title" | "heading" | "section_title" => {
            Some(SemClass::Heading)
        }
        "caption" | "figure_title" | "table_title" | "figure_caption" | "table_caption" => {
            Some(SemClass::Caption)
        }
        "header" | "page_header" => Some(SemClass::Header),
        "footer" | "page_footer" | "number" | "page_number" | "footnote" => {
            Some(SemClass::Footer)
        }
        "reference" => Some(SemClass::Reference),
        "equation" | "formula" | "formula_number" => Some(SemClass::Formula),
        "list" | "list_item" => Some(SemClass::ListItem),
        "code" => Some(SemClass::Code),
        "figure" | "image" | "chart" | "seal" | "header_image" | "footer_image" => {
            Some(SemClass::Abandon)
        }
        _ => None,
    }
}

fn paragraph_bbox_pt(paragraph: &crate::source::SourceParagraph) -> [f64; 4] {
    let pt = MICRO_POINTS_PER_POINT as f64;
    [
        paragraph.region.left as f64 / pt,
        paragraph.region.bottom as f64 / pt,
        paragraph.region.right as f64 / pt,
        paragraph.region.top as f64 / pt,
    ]
}

fn bbox_overlap(inner: &[f64; 4], outer: &[f64; 4]) -> f64 {
    let left = inner[0].max(outer[0]);
    let right = inner[2].min(outer[2]);
    let bottom = inner[1].max(outer[1]);
    let top = inner[3].min(outer[3]);
    if right <= left || top <= bottom {
        return 0.0;
    }
    let inner_area = ((inner[2] - inner[0]) * (inner[3] - inner[1])).max(1e-9);
    ((right - left) * (top - bottom)) / inner_area
}

fn analyzed_table_grid(table: &AnalyzedTable) -> Option<TableGrid> {
    if table.cells.len() < 2 {
        return None;
    }
    let pt = MICRO_POINTS_PER_POINT as f64;
    let to_micro = |value: f64| (value * pt) as Coord;
    let mut cells = Vec::with_capacity(table.cells.len());
    let mut derived = false;
    for cell in &table.cells {
        let row = cell.row;
        let column = cell.column;
        derived |= row.is_none() || column.is_none();
        cells.push(crate::grid::GridCell {
            left: to_micro(cell.bbox[0]),
            bottom: to_micro(cell.bbox[1]),
            right: to_micro(cell.bbox[2]),
            top: to_micro(cell.bbox[3]),
            row: row.unwrap_or(0),
            column: column.unwrap_or(0),
            row_span: cell.row_span.max(1),
            col_span: cell.col_span.max(1),
            header: cell.header,
        });
    }
    let mut grid = TableGrid {
        region: torcular_layout::Rect {
            left: to_micro(table.bbox[0]),
            bottom: to_micro(table.bbox[1]),
            right: to_micro(table.bbox[2]),
            top: to_micro(table.bbox[3]),
        },
        cells,
    };
    if derived {
        grid.index_cells();
    }
    Some(grid)
}
