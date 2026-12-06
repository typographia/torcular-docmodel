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
use crate::source::{SemClass, SourceLine, SourcePage, SourceParagraph};
use torcular_layout::{Coord, Rect, MICRO_POINTS_PER_POINT};

/// A whole-document analysis result.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LayoutAnalysis {
    /// Who produced the analysis ("ppocr", "slanet", "torcular-heuristic",
    /// ...); free-form, informational.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub producer: Option<String>,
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
    /// Detector confidence in [0, 1]; optional.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f64>,
    /// OCR/text lines for this region (scanned pages, OCR detectors).  When
    /// present they can fill a textless page or an empty paragraph.
    #[serde(default)]
    pub lines: Vec<AnalyzedLine>,
}

/// One OCR/text line inside a region; coordinates in PDF points.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnalyzedLine {
    pub bbox: [f64; 4],
    pub text: String,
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

    /// Apply the analysis to a source page, in one pass:
    ///
    /// 1. region labels override the paragraph classes (except cells);
    /// 2. OCR lines fill an empty paragraph, or synthesize a paragraph when
    ///    no paragraph overlaps the region (textless/scanned pages);
    /// 3. a complete reading order re-sorts paragraphs and lines.
    pub fn apply(&self, page: &mut SourcePage) {
        let mut best_ocr: Vec<Option<usize>> = vec![None; page.paragraphs.len()];
        for (index, paragraph) in page.paragraphs.iter_mut().enumerate() {
            let bbox = paragraph_bbox_pt(paragraph);
            let center = [(bbox[0] + bbox[2]) / 2.0, (bbox[1] + bbox[3]) / 2.0];
            let mut best: Option<(f64, SemClass)> = None;
            let mut best_lines: Option<(f64, usize)> = None;
            for (region_index, region) in self.regions.iter().enumerate() {
                let overlap = bbox_overlap(&region.bbox, &bbox);
                let inside = center[0] >= region.bbox[0]
                    && center[0] <= region.bbox[2]
                    && center[1] >= region.bbox[1]
                    && center[1] <= region.bbox[3];
                let score = if inside { 1.0 } else { overlap };
                if score <= 0.0 {
                    continue;
                }
                if let Some(class) = class_for_label(&region.label) {
                    if best.is_none_or(|(best_score, _)| score > best_score) {
                        best = Some((score, class));
                    }
                }
                if !region.lines.is_empty()
                    && best_lines.is_none_or(|(best_score, _)| score > best_score)
                {
                    best_lines = Some((score, region_index));
                }
            }
            if let Some((_, class)) = best {
                if paragraph.class != SemClass::TableCell {
                    paragraph.class = class;
                }
            }
            best_ocr[index] = best_lines.map(|(_, region_index)| region_index);
        }

        let mut used_regions = vec![false; self.regions.len()];
        for index in 0..page.paragraphs.len() {
            let Some(region_index) = best_ocr[index] else {
                continue;
            };
            let has_lines = page
                .lines
                .get(index)
                .is_some_and(|lines| !lines.is_empty());
            if !page.paragraphs[index].text.trim().is_empty() || has_lines {
                continue;
            }
            let region = &self.regions[region_index];
            let lines = ocr_lines(region);
            let Some(first) = lines.first() else {
                continue;
            };
            let size_pt = first.size_pt;
            page.paragraphs[index].text = region_text(region);
            page.paragraphs[index].size_pt = size_pt;
            if page.lines.len() <= index {
                page.lines.resize(index + 1, Vec::new());
            }
            page.lines[index] = lines;
            used_regions[region_index] = true;
        }

        let mut next_id = page
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.id)
            .max()
            .map_or(0, |id| id + 1);
        for (region_index, region) in self.regions.iter().enumerate() {
            if region.lines.is_empty() || used_regions[region_index] {
                continue;
            }
            let overlaps = page
                .paragraphs
                .iter()
                .any(|paragraph| bbox_overlap(&region.bbox, &paragraph_bbox_pt(paragraph)) > 0.5);
            if overlaps {
                continue;
            }
            let lines = ocr_lines(region);
            let Some(first) = lines.first() else {
                continue;
            };
            let size_pt = first.size_pt;
            let class = class_for_label(&region.label).unwrap_or(SemClass::Body);
            page.paragraphs.push(SourceParagraph {
                id: next_id,
                region: rect_from_bbox(&region.bbox),
                size_pt,
                class,
                text: region_text(region),
                line_anchored: false,
                has_vertical_line: false,
            });
            page.lines.push(lines);
            next_id += 1;
        }

        self.apply_reading_order(page);
    }

    fn apply_reading_order(&self, page: &mut SourcePage) {
        if !self.regions.iter().any(|region| region.order.is_some()) {
            return;
        }
        let order_of = |paragraph: &crate::source::SourceParagraph| -> Option<u32> {
            let bbox = paragraph_bbox_pt(paragraph);
            self.regions
                .iter()
                .filter(|region| bbox_overlap(&region.bbox, &bbox) > 0.5)
                .filter_map(|region| region.order)
                .min()
        };
        let orders: Vec<Option<u32>> = page.paragraphs.iter().map(order_of).collect();
        // A detector may cover only part of the page: reordering then would
        // push the uncovered paragraphs to the end.  Keep the builder order
        // unless the analysis orders every paragraph.
        if orders.iter().any(Option::is_none) {
            return;
        }
        let mut indices: Vec<usize> = (0..page.paragraphs.len()).collect();
        indices.sort_by_key(|index| orders[*index].unwrap_or(u32::MAX));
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
        // Generic / PP-Structure / PubLayNet / DocLayNet / MinerU prose labels.
        "text" | "plain_text" | "paragraph" | "abstract" | "content" | "text_block"
        | "text_level_0" => Some(SemClass::Body),
        "title" | "doc_title" | "paragraph_title" | "heading" | "section_title"
        | "section_header" => Some(SemClass::Heading),
        "caption" | "figure_title" | "table_title" | "figure_caption" | "table_caption"
        | "image_caption" | "code_caption" | "table_footnote" | "code_footnote" => {
            Some(SemClass::Caption)
        }
        "header" | "page_header" => Some(SemClass::Header),
        "footer" | "page_footer" | "number" | "page_number" | "aside_text" => {
            Some(SemClass::Footer)
        }
        "footnote" | "page_footnote" => Some(SemClass::Footnote),
        "reference" | "ref_text" | "reference_list" => Some(SemClass::Reference),
        "equation" | "formula" | "formula_number" | "interline_equation" => {
            Some(SemClass::Formula)
        }
        "list" | "list_item" | "list_item_body" => Some(SemClass::ListItem),
        "code" | "algorithm" => Some(SemClass::Code),
        "figure" | "picture" | "image" | "chart" | "seal" | "header_image"
        | "footer_image" => Some(SemClass::Abandon),
        // A table region is consumed by the cell split, not by classification.
        _ => None,
    }
}

/// The canonical label for a source class (the inverse of
/// [`class_for_label`] for the labels the heuristic analyzer emits).
///
/// `Table` maps to "table", which [`class_for_label`] deliberately maps back
/// to None: a whole-table region is never a classification target.
#[must_use]
pub fn label_for_class(class: SemClass) -> &'static str {
    match class {
        SemClass::Body | SemClass::TableCell => "text",
        SemClass::Heading => "title",
        SemClass::Caption => "caption",
        SemClass::Footnote => "footnote",
        SemClass::Header => "header",
        SemClass::Footer => "footer",
        SemClass::Formula => "equation",
        SemClass::Table => "table",
        SemClass::ListItem => "list_item",
        SemClass::Reference => "reference",
        SemClass::Code => "code",
        SemClass::Abandon => "figure",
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

/// The engine's own rule-based analysis, expressed in the same shape as a
/// detector's result.  This is what the write pass falls back to when no
/// external analysis covers a page, so heuristics and detectors share one
/// merge/apply path instead of two parallel pipelines.
pub mod heuristic {
    use super::{
        label_for_class, paragraph_bbox_pt, AnalyzedPage, AnalyzedRegion, AnalyzedTable, SemClass,
    };
    use crate::grid::TableGrid;
    use crate::source::{grid_from_rules_and_text, SourcePage};
    use torcular_layout::{PageRules, MICRO_POINTS_PER_POINT};

    /// The producer tag written on heuristic results.
    pub const PRODUCER: &str = "torcular-heuristic";

    /// Classify a page's paragraphs and derive rule-based tables.
    #[must_use]
    pub fn analyze_page(page: &SourcePage, rules: &PageRules) -> AnalyzedPage {
        let mut regions = Vec::with_capacity(page.paragraphs.len());
        let mut tables = Vec::new();
        for (index, (paragraph, lines)) in page.paragraphs.iter().zip(&page.lines).enumerate() {
            if matches!(paragraph.class, SemClass::Table | SemClass::TableCell) {
                continue;
            }
            regions.push(AnalyzedRegion {
                label: label_for_class(paragraph.class).to_string(),
                bbox: paragraph_bbox_pt(paragraph),
                order: Some(index as u32),
                confidence: None,
                lines: Vec::new(),
            });
            if lines.len() < 2
                || matches!(
                    paragraph.class,
                    SemClass::Abandon | SemClass::Formula | SemClass::Header | SemClass::Footer
                )
            {
                continue;
            }
            if let Some(grid) = grid_from_rules_and_text(paragraph.region, rules, lines) {
                tables.push(analyzed_table(&grid));
            }
        }
        AnalyzedPage {
            page: Some(page.index),
            regions,
            tables,
        }
    }

    fn analyzed_table(grid: &TableGrid) -> AnalyzedTable {
        let pt = MICRO_POINTS_PER_POINT as f64;
        let to_pt = |value: i64| value as f64 / pt;
        AnalyzedTable {
            bbox: [
                to_pt(grid.region.left),
                to_pt(grid.region.bottom),
                to_pt(grid.region.right),
                to_pt(grid.region.top),
            ],
            cells: grid
                .cells
                .iter()
                .map(|cell| super::AnalyzedCell {
                    bbox: [
                        to_pt(cell.left),
                        to_pt(cell.bottom),
                        to_pt(cell.right),
                        to_pt(cell.top),
                    ],
                    row: Some(cell.row),
                    column: Some(cell.column),
                    row_span: cell.row_span,
                    col_span: cell.col_span,
                    header: cell.header,
                })
                .collect(),
        }
    }
}


fn region_text(region: &AnalyzedRegion) -> String {
    region
        .lines
        .iter()
        .map(|line| line.text.trim())
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Synthesize source lines from a region's OCR lines.  The line box height
/// drives the font size (ascender+descender ≈ 1.33 em); the baseline sits
/// slightly above the box bottom so descenders stay inside.
fn ocr_lines(region: &AnalyzedRegion) -> Vec<SourceLine> {
    region
        .lines
        .iter()
        .filter(|line| !line.text.trim().is_empty())
        .map(|line| {
            let height = (line.bbox[3] - line.bbox[1]).max(1.0);
            let size_pt = (height * 0.75).clamp(4.0, 72.0);
            SourceLine {
                text: line.text.clone(),
                x_pt: line.bbox[0],
                baseline_pt: line.bbox[1] + size_pt * 0.2,
                width_pt: (line.bbox[2] - line.bbox[0]).max(1.0),
                segments: Vec::new(),
                fill_rgb: [0, 0, 0],
                runs_typography: Vec::new(),
                font: "OCR".to_string(),
                span_text: String::new(),
                style_spans: Vec::new(),
                words: Vec::new(),
                orientation_deg: 0,
                italic_angle_deg: 0.0,
                size_pt,
            }
        })
        .collect()
}

fn rect_from_bbox(bbox: &[f64; 4]) -> Rect {
    let pt = MICRO_POINTS_PER_POINT as f64;
    Rect {
        left: (bbox[0] * pt) as Coord,
        bottom: (bbox[1] * pt) as Coord,
        right: (bbox[2] * pt) as Coord,
        top: (bbox[3] * pt) as Coord,
    }
}

