//! Source facts for translation: the paragraph/line model the reader
//! builder produces, independent of any translation state.  Units are
//! authored from this (see TransDoc::split_cell_units); nothing here
//! knows about targets, policies or reports.

use serde::{Deserialize, Serialize};
use torcular_layout::{Coord, LayoutPage, Rect, MICRO_POINTS_PER_POINT};

use crate::grid::{grid_from_rules, GridCell, TableGrid};
use crate::translate::{
    CellSlot, LayoutBox, Policy, PolicyAction, TaggedText, TransDoc, TransUnit, UnitKind,
    UnitStatus, WordGlyph, WordSlot,
};
use crate::visual::{CharStyle, SourceRef};
pub use torcular_layout::PageRules;

/// Semantic role of a paragraph, consumed by the typesetter and the
/// translation policy (what to translate, what to skip).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SemClass {
    Body,
    Heading,
    Caption,
    Footnote,
    /// Page header — skipped by the default translation policy.
    Header,
    /// Page footer — skipped by the default translation policy.
    Footer,
    Formula,
    /// A whole table paragraph (content whose structure is unknown); the
    /// class policy skips it.
    Table,
    /// One table CELL carved out of a table paragraph by
    /// [`apply_cell_grids`]: it IS the translation unit.
    TableCell,
    ListItem,
    /// Decorative or non-content region; never translated.
    Abandon,
    Reference,
    Code,
}

/// One paragraph of source facts: its box, class, plain text and the
/// original-typography lines that backs it.  This is what the renderer
/// needs; translation state lives on the Trans unit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceParagraph {
    /// Page-local id (also the unit id the bridge assigns).
    pub id: u32,
    /// Union of the member lines' bounding boxes, in micro-points.
    pub region: Rect,
    /// Modal glyph size, in points.
    pub size_pt: f64,
    pub class: SemClass,
    /// Plain translatable text (lines joined with a space).
    pub text: String,
    /// The paragraph looks like a table body: emit each source line at its
    /// own anchor instead of re-flowing the merged text.
    pub line_anchored: bool,
    /// Any member line is vertical/rotated.
    pub has_vertical_line: bool,
}

/// A source line's seed: the joined run text plus the line's modal font
/// name.  Used by callers that rebuild a line's text from seeds.
pub struct SourceLineSeed<'a> {
    pub text: &'a str,
    pub font: &'a str,
}

/// Whether a font base name marks a bold face (style spans).
fn font_name_is_bold(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    // "medi" covers the LaTeX Nimbus Roman convention (NimbusRomNo9L-Medi
    // is the bold/semibold variant of the Computer Modern family).
    name.contains("bold")
        || name.contains("black")
        || name.contains("heavy")
        || name.contains("medi")
        || name.contains("semibold")
        || name.contains("demibold")
}

/// Whether a font base name marks an italic/oblique face (style spans).
fn font_name_is_italic(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.contains("italic") || name.contains("oblique") || name.contains("ital")
}

/// Builds the styled text and inline style spans of one line from its runs.
/// Returns `(text, spans)` when the line mixes bold/italic faces, `None`
/// when it is uniformly styled (or has no runs).
/// Word-space gap threshold.  Rule: a run gap is a SPACE when it reaches
/// the font's space-glyph advance.  The advance is measured from the
/// line's own painted whitespace glyphs when it has any (PDF-native);
/// otherwise the fallback is 0.2 em = 0.8 × the 0.25 em Latin standard
/// space width.  (docs/notes/translate-numeric-coupling-audit.md §5.3.)
fn space_gap_threshold(runs: &[FlatRun], size_m: Coord) -> Coord {
    let mut widths: Vec<Coord> = runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .filter(|(text, ..)| !text.is_empty() && text.chars().all(char::is_whitespace))
        .map(|(_, .., advance)| *advance)
        .filter(|advance| *advance > 0)
        .collect();
    if widths.is_empty() {
        return size_m / 5;
    }
    widths.sort_unstable();
    let median = widths[widths.len() / 2];
    // 0.8 × the measured space advance, at least 1 µpt.
    ((median * 4) / 5).max(1)
}

fn styled_runs(runs: &[FlatRun], size_m: Coord) -> Option<(String, Vec<SourceStyleSpan>)> {
    if runs.is_empty() {
        return None;
    }
    let mut sorted: Vec<&FlatRun> = runs
        .iter()
        .filter(|run| !run.text.trim().is_empty())
        .collect();
    sorted.sort_by_key(|run| run.x);
    let space_em = space_gap_threshold(runs, size_m);
    let mut text = String::new();
    let mut spans: Vec<SourceStyleSpan> = Vec::new();
    let mut previous_end_x: Option<Coord> = None;
    for run in sorted {
        if let Some(end) = previous_end_x {
            if run.x - end >= space_em
                && !text.ends_with(char::is_whitespace)
                && !run.text.starts_with(char::is_whitespace)
            {
                text.push(' ');
            }
        }
        previous_end_x = Some(run.x + run.advance);
        let start = text.chars().count() as u32;
        text.push_str(&run.text);
        let end = text.chars().count() as u32;
        let bold = font_name_is_bold(&run.font);
        let italic = font_name_is_italic(&run.font);
        let glyphs: Vec<SourceGlyph> = {
            let concatenated: String = run.glyphs.iter().map(|(text, ..)| text.as_str()).collect();
            // Synthetic spaces inserted between glyphs are positioning-only:
            // the glyph replay reproduces them through the TJ numbers, so a
            // whitespace-only difference still maps one-to-one.
            let strip = |value: &str| -> String {
                value.chars().filter(|ch| !ch.is_whitespace()).collect()
            };
            if strip(&concatenated) == strip(&run.text) {
                run.glyphs
                    .iter()
                    .map(|(text, x, y, advance)| SourceGlyph {
                        text: text.clone(),
                        x_pt: *x as f64 / MICRO_POINTS_PER_POINT as f64,
                        y_pt: *y as f64 / MICRO_POINTS_PER_POINT as f64,
                        advance_pt: *advance as f64 / MICRO_POINTS_PER_POINT as f64,
                    })
                    .collect()
            } else {
                Vec::new()
            }
        };
        match spans.last_mut() {
            Some(span)
                if span.bold == bold
                    && span.italic == italic
                    && span.fill_rgb == run.fill_rgb
                    && span.font == run.font
                    && (span.size_pt - run.size as f64 / MICRO_POINTS_PER_POINT as f64).abs()
                        < 0.05 =>
            {
                span.end = end;
                if span.glyphs.is_empty() || glyphs.is_empty() {
                    span.glyphs.clear();
                } else {
                    span.glyphs.extend(glyphs.iter().cloned());
                }
            }
            _ => spans.push(SourceStyleSpan {
                start,
                end,
                bold,
                italic,
                fill_rgb: run.fill_rgb,
                font: run.font.clone(),
                size_pt: run.size as f64 / MICRO_POINTS_PER_POINT as f64,
                glyphs,
            }),
        }
    }
    // `text` is authoritative even for uniform lines: it inserts the
    // synthetic spaces the extractor may have missed between runs, and the
    // word slots use the same gap rule, so their token counts agree by
    // construction.  A uniform line just carries no inline spans.
    if spans.iter().all(|span| {
        span.bold == spans[0].bold
            && span.italic == spans[0].italic
            && span.fill_rgb == spans[0].fill_rgb
            && span.font == spans[0].font
            && (span.size_pt - spans[0].size_pt).abs() < 0.05
    }) {
        spans.clear();
    }
    Some((text, spans))
}

/// True when the character starts a CJK word (ideographs, kana, hangul or
/// fullwidth forms) — used by the continuation merge for scripts that have
/// no case.
fn merge_column_groups<'a>(
    groups: Vec<Vec<&'a FlatLine>>,
    group_columns: &[usize],
    columns: &[(Coord, Coord)],
) -> Vec<Vec<&'a FlatLine>> {
    // A paragraph flowing from column c to column c+1 was split by the
    // column regrouping, so its two halves must join again or the
    // translation breaks mid-sentence.  Conservative guards: the left
    // group's last line ends mid-sentence (no terminator, well short of the
    // column width) and the right group's first line starts lowercase or
    // with CJK (never a heading or a list head).
    let span_width = columns
        .iter()
        .map(|(left, right)| right - left)
        .max()
        .unwrap_or(0);
    let terminator = |text: &str| {
        text.trim_end().chars().last().is_some_and(|last| {
            matches!(
                last,
                '.' | '!' | '?' | ':' | ';' | '。' | '！' | '？' | '：' | '；' | '”' | '’'
            )
        })
    };
    let mut merged: Vec<Vec<&FlatLine>> = Vec::with_capacity(groups.len());
    let mut group_index = 0usize;
    while group_index < groups.len() {
        let group = &groups[group_index];
        let column = group_columns[group_index];
        let can_continue = group_index + 1 < groups.len()
            && group_columns[group_index + 1] == column + 1
            && !group.last().is_some_and(|line| line.vertical);
        if can_continue {
            let last = group.last().expect("non-empty group");
            let column_width = columns
                .get(column)
                .map(|(left, right)| right - left)
                .unwrap_or(span_width);
            // The terminator check is the strong signal; justified columns
            // end full-width mid-sentence, so the next group's lowercase/
            // CJK start carries the continuation decision.
            let _ = column_width;
            let ends_open = !terminator(&last.text);
            let next_first = groups[group_index + 1].first().expect("non-empty group");
            let starts_lower = !next_first.vertical
                && next_first
                    .text
                    .trim_start()
                    .chars()
                    .next()
                    .is_some_and(|first| first.is_ascii_lowercase() || starts_cjk(first));
            if ends_open && starts_lower {
                let mut joined = group.clone();
                joined.extend(groups[group_index + 1].iter().copied());
                merged.push(joined);
                group_index += 2;
                continue;
            }
        }
        merged.push(group.clone());
        group_index += 1;
    }
    merged
}

fn starts_cjk(first: char) -> bool {
    matches!(first as u32,
        0x3000..=0x303F | 0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF
        | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

/// Role guess for v1: large single short lines are headings, page-edge
/// single lines are headers/footers, everything else is body text.
fn guess_class(
    block_bbox: &Rect,
    page_height: Coord,
    line_count: usize,
    size_pt: f64,
    body_mode: f64,
    char_count: usize,
) -> SemClass {
    let height = page_height.max(1);
    let top_band = block_bbox.top >= height - height / 8;
    let bottom_band = block_bbox.bottom <= height / 8;
    // Figure-internal text: a mockup/diagram drawn at a fraction of the
    // body size.  Kept verbatim in place (untranslated) — re-flowing it
    // would scatter the figure's labels across the page.
    if body_mode > 0.0 && size_pt > 0.0 && size_pt * 4.0 < body_mode * 3.0 {
        return SemClass::Abandon;
    }
    if line_count == 1 && char_count <= 120 {
        if top_band {
            return SemClass::Header;
        }
        if bottom_band {
            return SemClass::Footer;
        }
        // Heading: larger than body (≥1.15× instead of 1.3×), OR the
        // dominant font carries a bold/heavy face name (LaTeX Medi,
        // Helvetica-Bold, etc.) — both are strong heading signals.
        if body_mode > 0.0 && (size_pt >= body_mode * 1.15 || size_pt >= body_mode * 1.3) {
            return SemClass::Heading;
        }
    }
    SemClass::Body
}

/// A flattened layout line with the metadata paragraph building needs.
struct FlatLine {
    bbox: torcular_layout::Rect,
    baseline: torcular_layout::Coord,
    /// Line text in translation order with pdfium's overlap dedup applied.
    text: String,
    size: torcular_layout::Coord,
    font: String,
    vertical: bool,
    /// Text-axis orientation in degrees (0/90/180/270).
    orientation: i32,
    /// sRGB fill of the line's first run (style continuation).
    fill_rgb: [u8; 3],
    /// The line carries a run gap of ≥ 2 em (a table row's cell padding).
    row_like: bool,
    /// Non-whitespace runs of the line, unsorted — the raw material for
    /// cell-sized segments and verbatim run emission.
    runs: Vec<FlatRun>,
}

/// One run of a laid-out line, with everything verbatim emission needs to
/// reproduce it: a formula's sub- and superscript runs carry their own
/// font size AND baseline, and dropping either collapses the formula onto
/// the line baseline.
#[derive(Clone, Debug)]
struct FlatRun {
    text: String,
    font: String,
    x: torcular_layout::Coord,
    advance: torcular_layout::Coord,
    size: torcular_layout::Coord,
    baseline: torcular_layout::Coord,
    /// Per-glyph (text, origin.x, origin.y, advance.x): verbatim re-emission
    /// replays these exactly, so intra-run kerning and glyph baselines are
    /// reproduced instead of approximated by the font's advances.
    glyphs: Vec<(
        String,
        torcular_layout::Coord,
        torcular_layout::Coord,
        torcular_layout::Coord,
    )>,
    /// sRGB fill at the show operation (inline colour, e.g. link text).
    fill_rgb: [u8; 3],
    /// The face's /ItalicAngle in degrees (0 = upright/unknown).
    italic_angle_deg: f32,
}

impl SourceLine {
    /// The string a translation provider sees: the styled merged text when
    /// inline spans exist (span indices index exactly this string), the
    /// plain line text otherwise.
    pub fn translation_text(&self) -> &str {
        if self.span_text.is_empty() {
            &self.text
        } else {
            &self.span_text
        }
    }
}

/// One cell-sized segment of a source line: the runs between "large"
/// inter-run gaps (≥ 2 em — table cell padding).  Cell-anchored emission
/// translates and re-places each segment at its own anchor, so a table
/// row keeps its per-cell columns instead of one merged string.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SourceSeg {
    pub text: String,
    /// Segment-left x and ink width, in points (page space).
    pub x_pt: f64,
    pub width_pt: f64,
}

/// One run-shaped piece of a source line: the text between font changes,
/// with its own anchor and font.  Verbatim re-emission emits these
/// pieces independently, so a line mixing fonts (CJK prose with math
/// glyphs) keeps every piece in the font that can encode it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SourceRun {
    pub text: String,
    /// Run-left x, in points (page space).
    pub x_pt: f64,
    /// The run's advance width, in points.  The cell-grid residual rebuilds
    /// per-cell segments from runs and needs the same gap arithmetic the
    /// page builder uses.
    #[serde(default)]
    pub advance_pt: f64,
    /// The run's own font size, in points.  A formula sets its sub- and
    /// superscripts with smaller runs; verbatim emission reproduces the
    /// size per run.
    #[serde(default)]
    pub size_pt: f64,
    /// The run's own baseline, in points (page space).  Sub- and
    /// superscript runs sit off the line baseline; verbatim emission
    /// places each run at its own.
    #[serde(default)]
    pub baseline_pt: f64,
    /// The run's font base name.
    pub font: String,
    /// Per-glyph positions for exact verbatim replay.
    #[serde(default)]
    pub glyphs: Vec<SourceGlyph>,
    /// sRGB fill at the show operation (inline colour).
    #[serde(default)]
    pub fill_rgb: [u8; 3],
    /// The face's /ItalicAngle in degrees (0 = upright/unknown); the
    /// writer's synthetic oblique uses tan(this) with a 12° fallback.
    #[serde(default)]
    pub italic_angle_deg: f32,
}

/// One word slot of a source line: the word's left x and ink width.  A
/// word-preserving translation (the saturation mock, or an MT that keeps
/// the token count) is placed word-by-word at these slots, so word STARTS
/// and word widths mirror the source instead of only the line's ends.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SourceWord {
    pub text: String,
    pub x_pt: f64,
    pub width_pt: f64,
    /// Style of the word's first glyph (a superscript word carries the
    /// superscript run's face and size, not the line's).
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    #[serde(default)]
    pub fill_rgb: [u8; 3],
    #[serde(default)]
    pub font: String,
    #[serde(default)]
    pub size_pt: f64,
    /// The word's baseline in points (a raised table header or a
    /// superscript word differs from the line baseline).
    #[serde(default)]
    pub baseline_pt: f64,
    /// The word spans more than one style (e.g. an italic suffix glued to
    /// an upright word): it cannot be placed as one styled token.
    #[serde(default)]
    pub mixed: bool,
    #[serde(default)]
    pub glyphs: Vec<SourceGlyph>,
}

/// One glyph of a source run: its text and its exact page position.  The
/// verbatim writer replays these glyph by glyph, so intra-run kerning, the
/// source's own glyph order and off-baseline glyphs (formula subscripts)
/// reproduce exactly.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SourceGlyph {
    pub text: String,
    pub x_pt: f64,
    /// Glyph origin y (its own baseline), in points.
    pub y_pt: f64,
    /// Glyph advance width, in points.
    pub advance_pt: f64,
}

/// One inline style span of a source line, in CHARACTER indices of
/// [`SourceLine::span_text`]: a word or phrase set in a bold/italic face
/// inside an otherwise regular line (headings with emphasis, reference
/// titles, defined terms).  Translated lines re-emit the span in the bold
/// companion / synthetic oblique so the emphasis survives translation.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SourceStyleSpan {
    pub start: u32,
    pub end: u32,
    pub bold: bool,
    pub italic: bool,
    /// sRGB fill of the span (inline colour, e.g. link text).
    #[serde(default)]
    pub fill_rgb: [u8; 3],
    /// The run's font base name.  Inline MATH inside prose keeps this face
    /// on the translated line (an italic math `f` must not become an
    /// upright output-font letter).
    #[serde(default)]
    pub font: String,
    /// The run's font size in points (superscripts differ from the line).
    #[serde(default)]
    pub size_pt: f64,
    /// The span's source glyphs (text, x, y, advance).  Inline math replays
    /// them at their exact positions, so sized variants (braces/parens) and
    /// kerning match the source; empty when the run text carried synthetic
    /// spaces and cannot be mapped to glyphs one-to-one.
    #[serde(default)]
    pub glyphs: Vec<SourceGlyph>,
}

/// One source line of a paragraph, kept for re-emission in the original
/// typography (padding continuation pages draw these with the original
/// font resources and baselines instead of the output font).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SourceLine {
    pub text: String,
    /// Line-left x and baseline y, in points (page space).
    pub x_pt: f64,
    pub baseline_pt: f64,
    /// The line's ink width in points (bbox width) — the width the
    /// original typography filled.  Line-anchored emission normalises the
    /// translated line to this width with a horizontal text-matrix scale,
    /// so the clone reproduces the source line rhythm exactly.
    pub width_pt: f64,
    /// Cell-sized segments (see [`SourceSeg`]); empty when the line has no
    /// large inter-run gap (plain prose) — emission then falls back to the
    /// whole line.
    pub segments: Vec<SourceSeg>,
    /// The source font's resource name (page /Resources /Font key).
    pub font: String,
    /// The runs merged into one styled string (word spaces inserted at
    /// run gaps).  This is the translation unit when [`Self::style_spans`]
    /// is non-empty, so span indices are exact by construction.
    #[serde(default)]
    pub span_text: String,
    /// Inline bold/italic spans over [`Self::span_text`] (empty when the
    /// line is uniformly styled — the line-level flags handle it).
    #[serde(default)]
    pub style_spans: Vec<SourceStyleSpan>,
    /// Word slots derived from the run gaps (empty when the run split and
    /// the whitespace split disagree — no word anchoring then).
    #[serde(default)]
    pub words: Vec<SourceWord>,
    /// Text-axis orientation in degrees (0/90/180/270); rotated lines are
    /// emitted with a rotated text matrix at their source origin.
    #[serde(default)]
    pub orientation_deg: i32,
    /// Italic angle of the line's first slanted face in degrees (0 =
    /// upright); drives the synthetic-oblique shear of translated text.
    #[serde(default)]
    pub italic_angle_deg: f32,
    pub size_pt: f64,
    /// sRGB fill of the line's first run (style continuation).
    pub fill_rgb: [u8; 3],
    /// Run-shaped pieces (per-font text + anchor) for verbatim
    /// re-emission; empty when the runs were not captured.
    pub runs_typography: Vec<SourceRun>,
}

/// Detects vertical text columns from the x-projection of line boxes.
/// Returns column x-ranges, widest first.  Full-width lines (over 60% of
/// the analysed span) belong to every column they cross; gutters narrower
/// than 3% of the span are not trusted.
fn detect_columns(
    boxes: &[torcular_layout::Rect],
    span: torcular_layout::Rect,
) -> Vec<(torcular_layout::Coord, torcular_layout::Coord)> {
    let width = span.right - span.left;
    if width <= 0 {
        return vec![];
    }
    let buckets = 128usize;
    let mut covered = vec![0u32; buckets];
    for bbox in boxes {
        let line_width = bbox.right - bbox.left;
        // Full-width lines carry no column information.
        if line_width * 5 >= width * 3 {
            continue;
        }
        let first = (((bbox.left - span.left) * buckets as i64) / width)
            .clamp(0, buckets as i64 - 1) as usize;
        let last = (((bbox.right - span.left) * buckets as i64) / width)
            .clamp(0, buckets as i64 - 1) as usize;
        for bucket in covered.iter_mut().take(last + 1).skip(first) {
            *bucket += 1;
        }
    }
    // Runs of covered buckets = column candidates; require a real gap
    // (>= 3% of the span) between runs to split.
    let min_gap = width * 3 / 100;
    let mut columns: Vec<(torcular_layout::Coord, torcular_layout::Coord)> = Vec::new();
    let mut run: Option<(usize, usize)> = None;
    for (index, count) in covered.iter().enumerate() {
        if *count > 0 {
            run = match run {
                Some((first, _)) => Some((first, index)),
                None => Some((index, index)),
            };
        } else if let Some((first, last)) = run {
            let run_start = span.left + first as i64 * width / buckets as i64;
            let run_end = span.left + (last as i64 + 1) * width / buckets as i64;
            columns.push((run_start, run_end));
            run = None;
            let _ = min_gap;
        }
    }
    if let Some((first, last)) = run {
        let run_start = span.left + first as i64 * width / buckets as i64;
        let run_end = span.left + (last as i64 + 1) * width / buckets as i64;
        columns.push((run_start, run_end));
    }
    columns.sort_by_key(|(left, _)| std::cmp::Reverse(*left));
    columns
}

fn column_of(
    center: torcular_layout::Coord,
    columns: &[(torcular_layout::Coord, torcular_layout::Coord)],
    width: torcular_layout::Coord,
) -> usize {
    for (index, (left, right)) in columns.iter().enumerate() {
        if center >= *left && center <= *right {
            return index;
        }
        // Near-miss tolerance of one column-width tenth.
        let tolerance = width.max(1) / 10;
        if center >= left - tolerance && center <= right + tolerance {
            return index;
        }
    }
    columns.len() // full-width / unassigned
}

/// One glyph's text as a `String` (inline scalar or page text-table entry).
fn glyph_text_string(page: &LayoutPage, index: usize) -> Option<String> {
    let text = page.glyphs.get(index)?.text;
    if let Some(ch) = text.as_char() {
        return Some(ch.to_string());
    }
    let id = text.as_id()?;
    page.texts.get(id as usize).map(|text| text.to_string())
}

/// Builds the source paragraphs from one laid-out page.  Lines are
/// re-grouped per detected text column (a layout block can span columns),
/// vertically adjacent lines in one column join into a paragraph, and the
/// region is the group's bounding box.
///
/// The lines are returned aligned with the paragraph order, in original
/// typography.
pub fn build_source_paragraphs(
    page: &LayoutPage,
    page_height_pt: f64,
) -> (Vec<SourceParagraph>, Vec<Vec<SourceLine>>) {
    // The body-size mode: the most common (rounded) size across all runs on
    // the page, used by the heading heuristic.
    let mut size_counts: std::collections::BTreeMap<(String, i64), usize> = Default::default();
    for block in &page.blocks {
        for line in &block.lines {
            for run in page.line_runs(line) {
                let size_pt = run.font_size as f64 / MICRO_POINTS_PER_POINT as f64;
                *size_counts
                    .entry((run.font.to_string(), (size_pt * 4.0).round() as i64))
                    .or_insert(0) += run.text.chars().count();
            }
        }
    }
    let body_mode = size_counts
        .iter()
        .max_by_key(|(_, count)| *count)
        .map(|((_, quarter), _)| *quarter as f64 / 4.0)
        .unwrap_or(0.0);

    // Flatten every layout line; vertical/rotated lines keep their own
    // paragraph (column logic assumes horizontal text).
    let mut lines: Vec<FlatLine> = Vec::new();
    for block in &page.blocks {
        for line in &block.lines {
            if line.text.trim().is_empty() {
                continue;
            }
            let runs = page.line_runs(line);
            let table = page.table();
            let run_texts = torcular_layout::dedup_run_texts(runs, &table);
            let line_text = torcular_layout::join_run_texts(runs, &table, &run_texts);
            let size = runs.first().map(|run| run.font_size).unwrap_or(0);
            let vertical = runs.first().is_some_and(|run| run.vertical);
            let line_fill = runs.first().map(|run| run.fill_rgb).unwrap_or([0, 0, 0]);
            lines.push(FlatLine {
                bbox: line.bbox,
                baseline: line.baseline,
                text: line_text,
                size,
                fill_rgb: line_fill,
                font: runs
                    .first()
                    .map(|run| run.font.to_string())
                    .unwrap_or_default(),
                vertical,
                orientation: runs.first().map(|run| run.orientation).unwrap_or(0),
                // Row-like: a horizontal line whose runs carry an inter-run
                // gap of at least two em — the cell padding of a table row
                // (prose word gaps stay well under one em).
                row_like: if vertical || size <= 0 {
                    false
                } else {
                    let mut xs: Vec<(Coord, Coord)> = runs
                        .iter()
                        .filter(|run| !run.text.trim().is_empty())
                        .map(|run| (run.origin.x, run.advance.x))
                        .collect();
                    xs.sort_by_key(|(x, _)| *x);
                    let two_em = size * 2;
                    xs.windows(2).any(|pair| {
                        let (cur_x, cur_advance) = pair[0];
                        let (next_x, _) = pair[1];
                        next_x - (cur_x + cur_advance) >= two_em
                    })
                },
                runs: runs
                    .iter()
                    .enumerate()
                    .filter(|(_, run)| !run.text.trim().is_empty())
                    .map(|(index, run)| FlatRun {
                        text: run_texts[index].clone(),
                        font: run.font.to_string(),
                        x: run.origin.x,
                        advance: run.advance.x,
                        size: run.font_size,
                        baseline: run.origin.y,
                        italic_angle_deg: run.italic_angle_mdeg as f32 / 1000.0,
                        glyphs: run
                            .glyphs()
                            .filter_map(|index| {
                                let glyph = page.glyphs.get(index)?;
                                let text = glyph_text_string(page, index)?;
                                if text.is_empty() {
                                    return None;
                                }
                                Some((
                                    text,
                                    page.origin_base.x + glyph.origin[0],
                                    page.origin_base.y + glyph.origin[1],
                                    glyph.advance[0],
                                ))
                            })
                            .collect(),
                        fill_rgb: run.fill_rgb,
                    })
                    .collect(),
            });
        }
    }
    if lines.is_empty() {
        return (Vec::new(), Vec::new());
    }

    // Column split: unmark vertical lines so they never inform the
    // projection, then assign each line to a column index (columns.len()
    // means full-width/unassigned).
    let span_left = lines.iter().map(|line| line.bbox.left).min().unwrap_or(0);
    let span_right = lines.iter().map(|line| line.bbox.right).max().unwrap_or(0);
    let horizontal: Vec<torcular_layout::Rect> = lines
        .iter()
        .filter(|line| !line.vertical)
        .map(|line| line.bbox)
        .collect();
    let columns = detect_columns(
        &horizontal,
        torcular_layout::Rect {
            left: span_left,
            right: span_right,
            bottom: 0,
            top: 0,
        },
    );
    let span_width = (span_right - span_left).max(1);
    let assigned: Vec<(usize, &FlatLine)> = lines
        .iter()
        .map(|line| {
            if line.vertical {
                (columns.len(), line)
            } else {
                let center = (line.bbox.left + line.bbox.right) / 2;
                (column_of(center, &columns, span_width), line)
            }
        })
        .collect();

    // Regroup within each column: sort by baseline, join lines whose
    // vertical gap is small relative to the line height and whose boxes
    // overlap horizontally.  The result keeps column order left-to-right
    // (reading order repair across columns is a later slice).
    let mut groups: Vec<Vec<&FlatLine>> = Vec::new();
    let mut group_columns: Vec<usize> = Vec::new();
    for column in 0..=columns.len() {
        let mut column_lines: Vec<&FlatLine> = assigned
            .iter()
            .filter(|(assigned_column, _)| *assigned_column == column)
            .map(|(_, line)| *line)
            .collect();
        column_lines.sort_by_key(|line| (std::cmp::Reverse(line.baseline), line.bbox.left));
        let mut current: Vec<&FlatLine> = Vec::new();
        for line in column_lines {
            let join = match current.last() {
                Some(previous) => {
                    let gap = previous.baseline - line.baseline;
                    let height = (previous.bbox.top - previous.bbox.bottom)
                        .max(line.bbox.top - line.bbox.bottom)
                        .max(1);
                    // Font-size similarity: figure-internal text (a mockup
                    // drawn at a fraction of the body size) must never join
                    // body lines even when the baselines are adjacent — the
                    // joined paragraph re-flows the mockup text across the
                    // whole page and every original position is lost.
                    let size_close = {
                        let (a, b) = (previous.size.max(1), line.size.max(1));
                        let ratio = if a > b { a * 4 / b } else { b * 4 / a };
                        ratio >= 3
                    };
                    gap > 0
                        && size_close
                        && gap <= height * 8 / 5
                        && line.bbox.right > previous.bbox.left
                        && line.bbox.left < previous.bbox.right
                }
                None => true,
            };
            if join {
                current.push(line);
            } else {
                if !current.is_empty() {
                    groups.push(std::mem::take(&mut current));
                    group_columns.push(column);
                }
                current.push(line);
            }
        }
        if !current.is_empty() {
            groups.push(current);
            group_columns.push(column);
        }
    }

    // Cross-column continuation merge (see merge_column_groups).
    if groups.len() >= 2 {
        groups = merge_column_groups(groups, &group_columns, &columns);
    }

    let mut paragraphs: Vec<SourceParagraph> = Vec::new();
    let mut paragraph_lines: Vec<Vec<SourceLine>> = Vec::new();
    for (index, group) in groups.iter().enumerate() {
        let char_count: usize = group.iter().map(|line| line.text.chars().count()).sum();
        if char_count == 0 {
            continue;
        }
        let region_left = group.iter().map(|line| line.bbox.left).min().unwrap_or(0);
        let region_bottom = group.iter().map(|line| line.bbox.bottom).min().unwrap_or(0);
        let region_right = group.iter().map(|line| line.bbox.right).max().unwrap_or(0);
        let region_top = group.iter().map(|line| line.bbox.top).max().unwrap_or(0);
        let region = torcular_layout::Rect {
            left: region_left,
            bottom: region_bottom,
            right: region_right,
            top: region_top,
        };
        // Modal (font, size) within the group — reconstructed from the runs
        // that overlap the member lines through the block walk.
        let mut group_counts: std::collections::BTreeMap<(String, i64), usize> = Default::default();
        for block in &page.blocks {
            for line in &block.lines {
                if !group.iter().any(|member| {
                    member.text == line.text.as_str() && member.baseline == line.baseline
                }) {
                    continue;
                }
                for run in page.line_runs(line) {
                    let size_pt = run.font_size as f64 / MICRO_POINTS_PER_POINT as f64;
                    *group_counts
                        .entry((run.font.to_string(), (size_pt * 4.0).round() as i64))
                        .or_insert(0) += run.text.chars().count();
                }
            }
        }
        let modal = group_counts
            .iter()
            .max_by_key(|(_, count)| *count)
            .map(|((font, quarter), _)| (font.clone(), *quarter as f64 / 4.0));
        let (_font, size_pt) = modal.unwrap_or_else(|| ("unknown".into(), 10.0));
        let line_count = group.len();
        // Table-body shape: several row-like lines (multi-column rows with
        // ≥ 2 em cell gaps) on a line-anchored paragraph.  Re-flowing such
        // a group destroys the cell columns; the typesetter instead re-emits
        // each source line at its own anchor.
        let row_like_count = group.iter().filter(|line| line.row_like).count();
        let has_vertical_line = group.iter().any(|line| line.vertical);
        let line_anchored =
            line_count >= 3 && row_like_count * 5 >= line_count * 3 && !has_vertical_line;
        let class = guess_class(
            &region,
            (page_height_pt * MICRO_POINTS_PER_POINT as f64) as Coord,
            line_count,
            size_pt,
            body_mode,
            char_count,
        );
        paragraph_lines.push(
            group
                .iter()
                .map(|line| {
                    let size_m = if line.size > 0 {
                        line.size
                    } else {
                        10 * MICRO_POINTS_PER_POINT as i64
                    };
                    let two_em = size_m * 2;
                    let space_em = space_gap_threshold(&line.runs, size_m);
                    // Merge runs into cell-sized segments (µpt space):
                    // split where the inter-run gap reaches two em (cell
                    // padding), join closer runs, inserting a space for
                    // word-sized gaps so prose words stay separate.
                    let mut sorted: Vec<&FlatRun> = line.runs.iter().collect();
                    sorted.sort_by_key(|run| run.x);
                    let mut merged: Vec<(String, torcular_layout::Coord, torcular_layout::Coord)> =
                        Vec::new();
                    for run in sorted {
                        match merged.last_mut() {
                            Some((seg_text, seg_x, seg_w))
                                if run.x - (*seg_x + *seg_w) < two_em =>
                            {
                                if run.x - (*seg_x + *seg_w) >= space_em {
                                    seg_text.push(' ');
                                }
                                seg_text.push_str(&run.text);
                                *seg_w = run.x + run.advance - *seg_x;
                            }
                            _ => merged.push((run.text.clone(), run.x, run.advance)),
                        }
                    }
                    let mut segments: Vec<SourceSeg> = merged
                        .iter()
                        .map(|(text, x, width)| SourceSeg {
                            text: text.clone(),
                            x_pt: *x as f64 / MICRO_POINTS_PER_POINT as f64,
                            width_pt: *width as f64 / MICRO_POINTS_PER_POINT as f64,
                        })
                        .collect();
                    if segments.len() < 2 {
                        // Plain prose line: whole-line emission.
                        segments.clear();
                    }
                    let runs_typography = line
                        .runs
                        .iter()
                        .map(|run| SourceRun {
                            text: run.text.clone(),
                            x_pt: run.x as f64 / MICRO_POINTS_PER_POINT as f64,
                            advance_pt: run.advance as f64 / MICRO_POINTS_PER_POINT as f64,
                            size_pt: run.size as f64 / MICRO_POINTS_PER_POINT as f64,
                            baseline_pt: run.baseline as f64 / MICRO_POINTS_PER_POINT as f64,
                            font: run.font.clone(),
                            glyphs: run
                                .glyphs
                                .iter()
                                .map(|(text, x, y, advance)| SourceGlyph {
                                    text: text.clone(),
                                    x_pt: *x as f64 / MICRO_POINTS_PER_POINT as f64,
                                    y_pt: *y as f64 / MICRO_POINTS_PER_POINT as f64,
                                    advance_pt: *advance as f64 / MICRO_POINTS_PER_POINT as f64,
                                })
                                .collect(),
                            fill_rgb: run.fill_rgb,
                            italic_angle_deg: run.italic_angle_deg,
                        })
                        .collect();
                    let styled = styled_runs(&line.runs, size_m);
                    let (span_text, style_spans) = match styled {
                        Some((text, spans)) => (text, spans),
                        None => (String::new(), Vec::new()),
                    };
                    // Word slots from the GLYPH stream: a run can span
                    // several words, so the boundary is a >= 0.2 em gap
                    // between consecutive glyphs (or a whitespace glyph).
                    // The token count is checked against the merged text's
                    // whitespace split; only a matching split is usable for
                    // word-for-word placement.
                    let words: Vec<SourceWord> = {
                        let mut glyphs: Vec<(&(String, Coord, Coord, Coord), &FlatRun)> = line
                            .runs
                            .iter()
                            .flat_map(|run| run.glyphs.iter().map(move |glyph| (glyph, run)))
                            .collect();
                        glyphs.sort_by_key(|((_, x, _, _), _)| *x);
                        // Token boundaries come from the merged TEXT, not a
                        // gap heuristic: a run text can carry a trailing
                        // space ("interferometry " before a period) that
                        // the glyph stream never paints, and the old glyph
                        // gap merged those two tokens.  The glyph stream's
                        // whitespace-stripped text must equal the merged
                        // text's; then each span-text token maps to a
                        // contiguous glyph slice.
                        let stripped: String = glyphs
                            .iter()
                            .flat_map(|((text, ..), _)| {
                                text.chars().filter(|ch| !ch.is_whitespace())
                            })
                            .collect();
                        let expected: String =
                            span_text.chars().filter(|ch| !ch.is_whitespace()).collect();
                        let mut words: Vec<SourceWord> = Vec::new();
                        if !span_text.is_empty() && stripped == expected {
                            let mut tokens: Vec<(usize, usize)> = Vec::new();
                            let mut offset = 0usize;
                            for token in span_text.split_whitespace() {
                                let len = token.chars().count();
                                tokens.push((offset, offset + len));
                                offset += len;
                            }
                            let mut glyph_index = 0usize;
                            let mut consumed = 0usize;
                            let mut ok = true;
                            for &(token_start, token_end) in &tokens {
                                let mut word_glyphs: Vec<SourceGlyph> = Vec::new();
                                let mut first_x: Option<Coord> = None;
                                let mut first_y: Option<Coord> = None;
                                let mut last_end: Coord = 0;
                                let mut first_run: Option<&FlatRun> = None;
                                let mut mixed = false;
                                while glyph_index < glyphs.len() {
                                    let ((text, x, y, advance), run) = glyphs[glyph_index];
                                    let len = text.chars().filter(|ch| !ch.is_whitespace()).count();
                                    if len == 0 {
                                        glyph_index += 1;
                                        continue;
                                    }
                                    let glyph_start = consumed;
                                    let glyph_end = consumed + len;
                                    if glyph_end <= token_start {
                                        consumed = glyph_end;
                                        glyph_index += 1;
                                        continue;
                                    }
                                    if glyph_start >= token_end {
                                        break;
                                    }
                                    // A glyph cannot straddle a token
                                    // boundary: fall back to no word slots
                                    // rather than mis-assigning ink.
                                    if glyph_start < token_start || glyph_end > token_end {
                                        ok = false;
                                        break;
                                    }
                                    if let Some(reference) = first_run {
                                        if !mixed
                                            && (font_name_is_bold(&reference.font)
                                                != font_name_is_bold(&run.font)
                                                || font_name_is_italic(&reference.font)
                                                    != font_name_is_italic(&run.font)
                                                || reference.fill_rgb != run.fill_rgb
                                                || reference.font != run.font
                                                || (reference.size - run.size).abs() as f64
                                                    / MICRO_POINTS_PER_POINT as f64
                                                    >= 0.05)
                                        {
                                            mixed = true;
                                        }
                                    } else {
                                        first_x = Some(*x);
                                        first_y = Some(*y);
                                        first_run = Some(run);
                                    }
                                    if let Some(y0) = first_y {
                                        if (*y - y0).abs() as f64 / MICRO_POINTS_PER_POINT as f64
                                            >= 0.5
                                        {
                                            mixed = true;
                                        }
                                    }
                                    word_glyphs.push(SourceGlyph {
                                        text: text.clone(),
                                        x_pt: *x as f64 / MICRO_POINTS_PER_POINT as f64,
                                        y_pt: *y as f64 / MICRO_POINTS_PER_POINT as f64,
                                        advance_pt: *advance as f64 / MICRO_POINTS_PER_POINT as f64,
                                    });
                                    last_end = *x + *advance;
                                    consumed = glyph_end;
                                    glyph_index += 1;
                                    if glyph_end >= token_end {
                                        break;
                                    }
                                }
                                if !ok {
                                    break;
                                }
                                let (Some(first_x), Some(run)) = (first_x, first_run) else {
                                    ok = false;
                                    break;
                                };
                                let text: String = word_glyphs
                                    .iter()
                                    .map(|glyph| glyph.text.as_str())
                                    .collect();
                                words.push(SourceWord {
                                    text,
                                    x_pt: first_x as f64 / MICRO_POINTS_PER_POINT as f64,
                                    width_pt: (last_end - first_x) as f64
                                        / MICRO_POINTS_PER_POINT as f64,
                                    bold: font_name_is_bold(&run.font),
                                    italic: font_name_is_italic(&run.font),
                                    fill_rgb: run.fill_rgb,
                                    font: run.font.clone(),
                                    size_pt: run.size as f64 / MICRO_POINTS_PER_POINT as f64,
                                    baseline_pt: first_y.unwrap_or(run.baseline) as f64
                                        / MICRO_POINTS_PER_POINT as f64,
                                    mixed,
                                    glyphs: word_glyphs,
                                });
                            }
                            if !ok {
                                words.clear();
                            }
                        }
                        words
                    };
                    let words = if !span_text.is_empty()
                        && words.len() == span_text.split_whitespace().count()
                    {
                        words
                    } else {
                        Vec::new()
                    };
                    SourceLine {
                        text: line.text.to_string(),
                        x_pt: line.bbox.left as f64 / MICRO_POINTS_PER_POINT as f64,
                        baseline_pt: line.baseline as f64 / MICRO_POINTS_PER_POINT as f64,
                        width_pt: (line.bbox.right - line.bbox.left) as f64
                            / MICRO_POINTS_PER_POINT as f64,
                        segments,
                        fill_rgb: line.fill_rgb,
                        runs_typography,
                        font: line.font.clone(),
                        span_text,
                        style_spans,
                        words,
                        orientation_deg: line.orientation,
                        italic_angle_deg: line
                            .runs
                            .iter()
                            .map(|run| run.italic_angle_deg)
                            .find(|angle| angle.abs() >= 1.0)
                            .unwrap_or(0.0),
                        size_pt: line.size as f64 / MICRO_POINTS_PER_POINT as f64,
                    }
                })
                .collect(),
        );
        paragraphs.push(SourceParagraph {
            id: index as u32,
            region,
            size_pt,
            class,
            text: group
                .iter()
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>()
                .join(" "),
            line_anchored,
            has_vertical_line,
        });
    }
    (paragraphs, paragraph_lines)
}

/// Character ranges (start, end) of tokens that must NEVER be translated:
/// URLs, DOIs, e-mail addresses and arXiv identifiers.  They are data, not
/// language — a translation provider would corrupt them, and a reader must
/// keep them byte-identical.
pub fn protected_spans(text: &str) -> Vec<(u32, u32)> {
    let chars: Vec<char> = text.chars().collect();
    let mut spans: Vec<(u32, u32)> = Vec::new();
    let mut index = 0usize;
    while index < chars.len() {
        if chars[index].is_whitespace() {
            index += 1;
            continue;
        }
        let start = index;
        while index < chars.len() && !chars[index].is_whitespace() {
            index += 1;
        }
        let raw: String = chars[start..index].iter().collect();
        // Trailing punctuation stays outside the protected span.
        let trimmed = raw.trim_end_matches(|ch: char| {
            matches!(
                ch,
                ',' | '.' | ';' | ':' | ')' | ']' | '}' | '!' | '?' | '\'' | '"'
            )
        });
        // Leading opening punctuation is not part of the token either.
        let leading: String = trimmed
            .trim_start_matches(|ch: char| matches!(ch, '(' | '[' | '{' | '<' | '\'' | '"'))
            .to_string();
        if leading.is_empty() {
            continue;
        }
        let lower = leading.to_ascii_lowercase();
        let bare_doi = if let Some(rest) = lower.strip_prefix("10.") {
            let digits: usize = rest.chars().take_while(|ch| ch.is_ascii_digit()).count();
            digits >= 4 && leading.contains('/')
        } else {
            false
        };
        let looks_protected = lower.starts_with("http://")
            || lower.starts_with("https://")
            || lower.starts_with("ftp://")
            || lower.starts_with("www.")
            || lower.starts_with("mailto:")
            || lower.starts_with("doi:")
            || lower.starts_with("arxiv:")
            || bare_doi
            || (leading.contains('@') && leading.contains('.'));
        if looks_protected {
            let lead_offset = trimmed.len() - leading.len();
            let start_u32 = (start + lead_offset) as u32;
            let end_u32 = start_u32 + leading.chars().count() as u32;
            match spans.last_mut() {
                Some(last) if last.1 >= start_u32 => last.1 = end_u32,
                _ => spans.push((start_u32, end_u32)),
            }
        }
    }
    // Symbols are notation, not language: bullets, arrows, geometric shapes
    // and box-drawing characters stay byte-identical.  A translation that
    // "shifts" a bullet produces a character the output font cannot even
    // paint (U+2022 -> U+2023), which used to silently drop the bullet.
    let mut index = 0usize;
    while index < chars.len() {
        if !keep_symbol_char(chars[index]) {
            index += 1;
            continue;
        }
        let start = index;
        while index < chars.len() && keep_symbol_char(chars[index]) {
            index += 1;
        }
        let start_u32 = start as u32;
        let end_u32 = index as u32;
        // Collect the symbol run; the union pass below merges it with any
        // protected token it touches.  (The old `last_mut` merge assumed
        // the symbol came AFTER every token span: a leading bullet and a
        // URL later in the line produced an inverted range (15,1), which
        // then panicked the translation splice.)
        spans.push((start_u32, end_u32));
    }
    spans.sort_unstable();
    let mut merged: Vec<(u32, u32)> = Vec::with_capacity(spans.len());
    for span in spans {
        match merged.last_mut() {
            Some(last) if span.0 <= last.1 => last.1 = last.1.max(span.1),
            _ => merged.push(span),
        }
    }
    merged
}

/// Characters that are notation rather than language: bullets, arrows,
/// geometric shapes and box-drawing pieces.  They must never be translated.
fn keep_symbol_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x00B7
            | 0x2022
            | 0x2023
            | 0x2043
            | 0x2219
            | 0x2190..=0x21FF
            | 0x2500..=0x257F
            | 0x25A0..=0x25FF
            | 0x2600..=0x27BF
            | 0x2B00..=0x2BFF
    )
}

/// Deterministic grid for a table region: vector rules first; when the
/// table is horizontal-rule-only (booktabs), column boundaries come from
/// the text geometry — a vertical boundary exists where a ≥3 pt gap
/// between runs appears in most rows.  No structure model involved.
pub fn grid_from_rules_and_text(
    region: Rect,
    rules: &PageRules,
    lines: &[SourceLine],
) -> Option<TableGrid> {
    if let Some(grid) = grid_from_rules(region, rules) {
        return Some(grid);
    }
    const PT: Coord = MICRO_POINTS_PER_POINT;
    let tol = PT / 2;
    let width = region.right - region.left;
    if width <= 0 {
        return None;
    }
    let mut ys: Vec<Coord> = Vec::new();
    let mut left = Coord::MAX;
    let mut right = Coord::MIN;
    for &(x0, x1, y) in &rules.horizontal {
        if y < region.bottom - tol || y > region.top + tol {
            continue;
        }
        let overlap = x1.min(region.right) - x0.max(region.left);
        if overlap * 5 < width * 2 {
            continue;
        }
        ys.push(y);
        left = left.min(x0);
        right = right.max(x1);
    }
    ys.sort_unstable();
    let mut merged: Vec<Coord> = Vec::new();
    for value in ys {
        match merged.last_mut() {
            Some(last) if value - *last <= PT => *last = (*last + value) / 2,
            _ => merged.push(value),
        }
    }
    if merged.len() < 2 || right - left < 2 * PT {
        return None;
    }
    let ys = merged;
    let top = *ys.last().expect("non-empty");
    let bottom = ys[0];
    // Text rows inside the ruled band, as run intervals.
    let rows: Vec<Vec<(Coord, Coord)>> = lines
        .iter()
        .filter_map(|line| {
            let baseline = (line.baseline_pt * PT as f64) as Coord;
            if baseline < bottom - PT || baseline > top + PT {
                return None;
            }
            let mut intervals: Vec<(Coord, Coord)> = line
                .runs_typography
                .iter()
                .filter(|run| !run.text.trim().is_empty())
                .map(|run| {
                    let x0 = (run.x_pt * PT as f64) as Coord;
                    (x0, x0 + (run.advance_pt * PT as f64) as Coord)
                })
                .collect();
            intervals.sort_unstable();
            (!intervals.is_empty()).then_some(intervals)
        })
        .collect();
    if rows.len() < 2 {
        return None;
    }
    let row_gaps = |intervals: &[(Coord, Coord)]| -> Vec<(Coord, Coord)> {
        intervals
            .windows(2)
            .filter_map(|pair| {
                let gap = pair[1].0 - pair[0].1;
                (gap >= 3 * PT).then_some((pair[0].1, pair[1].0))
            })
            .collect()
    };
    let mut midpoints: Vec<Coord> = rows
        .iter()
        .flat_map(|row| row_gaps(row))
        .map(|(x0, x1)| (x0 + x1) / 2)
        .collect();
    if midpoints.is_empty() {
        return None;
    }
    midpoints.sort_unstable();
    let mut centers: Vec<Coord> = Vec::new();
    for value in midpoints {
        match centers.last_mut() {
            Some(last) if value - *last <= 3 * PT => *last = (*last + value) / 2,
            _ => centers.push(value),
        }
    }
    // Keep only boundaries most rows agree on (cell padding exists in every
    // row; a one-off wide word gap does not).
    let support_floor = (rows.len() * 6 + 9) / 10; // ceil(0.6 * rows)
    let mut separators: Vec<Coord> = Vec::new();
    for center in centers {
        let support = rows
            .iter()
            .filter(|row| {
                row_gaps(row)
                    .iter()
                    .any(|(x0, x1)| center - tol >= *x0 && center + tol <= *x1)
            })
            .count();
        if support >= support_floor.max(2)
            && center > left + 3 * PT
            && center < right - 3 * PT
            && separators
                .last()
                .is_none_or(|last| center - *last >= 3 * PT)
        {
            separators.push(center);
        }
    }
    if separators.is_empty() || ys.len() < 2 {
        return None;
    }
    let mut xs: Vec<Coord> = Vec::with_capacity(separators.len() + 2);
    xs.push(left);
    xs.extend(separators);
    xs.push(right);
    let bands = ys.len().saturating_sub(1);
    let mut cells: Vec<GridCell> = Vec::new();
    for (column, pair) in xs.windows(2).enumerate() {
        if pair[1] - pair[0] < PT {
            continue;
        }
        for (band, row) in ys.windows(2).enumerate() {
            if row[1] - row[0] < PT {
                continue;
            }
            cells.push(GridCell {
                left: pair[0],
                bottom: row[0],
                right: pair[1],
                top: row[1],
                row: (bands - 1 - band) as u32,
                column: column as u32,
                ..GridCell::default()
            });
        }
    }
    if cells.len() < 4 {
        return None;
    }
    Some(TableGrid {
        region: Rect {
            left,
            bottom,
            right,
            top,
        },
        cells,
    })
}

/// Fraction of the paragraph region covered by the grid region.
fn overlap_fraction(inner: &Rect, outer: &Rect) -> f64 {
    let left = inner.left.max(outer.left);
    let right = inner.right.min(outer.right);
    let bottom = inner.bottom.max(outer.bottom);
    let top = inner.top.min(outer.top);
    if right <= left || top <= bottom {
        return 0.0;
    }
    let area = (inner.right - inner.left).max(1) as f64 * (inner.top - inner.bottom).max(1) as f64;
    ((right - left) as f64 * (top - bottom) as f64) / area
}

/// Replaces table paragraphs covered by `grids` with one paragraph per
/// cell: the cell's source runs across all its visual lines become one
/// translatable text and the cell box becomes the reflow region — a
/// multi-line cell is translated as a unit and wrapped inside its own
/// cell instead of being re-anchored line by line (which breaks as soon
/// as the translation changes length).
///
/// The rewrite is all-or-nothing per paragraph: when any run of the
/// paragraph falls outside every cell (a structure-model miss, or text
/// that belongs to the table's surroundings), the paragraph keeps its
/// original per-line treatment so no content can be dropped.
pub fn apply_cell_grids(
    grids: &[TableGrid],
    paragraphs: Vec<SourceParagraph>,
    source_lines: Vec<Vec<SourceLine>>,
) -> (Vec<SourceParagraph>, Vec<Vec<SourceLine>>) {
    apply_cell_grids_tracked(grids, paragraphs, source_lines).0
}

/// One cell paragraph produced by [`apply_cell_grids_tracked`]: the paragraph
/// id plus where it sits in its grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellSlotAssignment {
    pub paragraph_id: u32,
    /// Index into the grids slice passed in.
    pub grid: u32,
    pub row: u32,
    pub column: u32,
    pub row_span: u32,
    pub col_span: u32,
    pub header: bool,
}

/// The tracked form of [`apply_cell_grids`]: it also reports which grid cell
/// each synthesized cell paragraph stands for, so the Trans layer can carry
/// the row/column position on the unit.
pub fn apply_cell_grids_tracked(
    grids: &[TableGrid],
    paragraphs: Vec<SourceParagraph>,
    source_lines: Vec<Vec<SourceLine>>,
) -> (
    (Vec<SourceParagraph>, Vec<Vec<SourceLine>>),
    Vec<CellSlotAssignment>,
) {
    const PT: f64 = MICRO_POINTS_PER_POINT as f64;
    let mut assignments: Vec<CellSlotAssignment> = Vec::new();
    if grids.is_empty() {
        return ((paragraphs, source_lines), assignments);
    }
    let mut next_id = paragraphs
        .iter()
        .map(|paragraph| paragraph.id)
        .max()
        .map_or(0, |id| id + 1);
    let mut out_paragraphs: Vec<SourceParagraph> = Vec::with_capacity(paragraphs.len());
    let mut out_lines: Vec<Vec<SourceLine>> = Vec::with_capacity(source_lines.len());
    for (paragraph, lines) in paragraphs.into_iter().zip(source_lines) {
        let Some((grid_index, grid)) = grids
            .iter()
            .enumerate()
            .find(|(_, grid)| overlap_fraction(&paragraph.region, &grid.region) >= 0.5)
        else {
            out_paragraphs.push(paragraph);
            out_lines.push(lines);
            continue;
        };
        // Cell assignment for every run; any run outside all cells aborts
        // the rewrite for this paragraph.
        let mut cell_runs: Vec<Vec<(f64, SourceRun)>> = vec![Vec::new(); grid.cells.len()];
        let mut unassigned_runs: Vec<(f64, SourceRun)> = Vec::new();
        let mut total_runs = 0usize;
        for line in &lines {
            for run in &line.runs_typography {
                if run.text.trim().is_empty() {
                    continue;
                }
                total_runs += 1;
                // A formula's sub/superscript run sits off the line
                // baseline; the row it belongs to is its own baseline's row.
                let baseline = if run.baseline_pt > 0.0 {
                    (run.baseline_pt * PT) as Coord
                } else {
                    (line.baseline_pt * PT) as Coord
                };
                let x = (run.x_pt * PT) as Coord;
                // Nearest cell in the run's row, not strict containment:
                // structure-model boxes approximate the ruled cells and a
                // run can start a few 1/100 pt outside its cell's left
                // edge.  A run farther than 60% of the cell width from
                // every cell of its row means the grid does not describe
                // this paragraph, and the rewrite aborts (content safety).
                let row: Vec<usize> = grid
                    .cells
                    .iter()
                    .enumerate()
                    .filter(|(_, cell)| {
                        cell.contains_y(baseline)
                            || (baseline >= cell.bottom - 1_000 && baseline <= cell.top + 1_000)
                    })
                    .map(|(index, _)| index)
                    .collect();
                let target = row
                    .into_iter()
                    .map(|index| {
                        let cell = &grid.cells[index];
                        let distance = if x < cell.left {
                            cell.left - x
                        } else if x > cell.right {
                            x - cell.right
                        } else {
                            0
                        };
                        (index, distance, (cell.right - cell.left).max(1))
                    })
                    .min_by_key(|(_, distance, _)| *distance)
                    .filter(|(_, distance, width)| *distance * 5 <= *width * 3)
                    .map(|(index, _, _)| index);
                let run_baseline = if run.baseline_pt > 0.0 {
                    run.baseline_pt
                } else {
                    line.baseline_pt
                };
                match target {
                    Some(index) => cell_runs[index].push((run_baseline, run.clone())),
                    None => unassigned_runs.push((run_baseline, run.clone())),
                }
            }
        }
        if std::env::var_os("TORCULAR_DEBUG_CELLS").is_some() {
            eprintln!(
                "cells: paragraph {:?} region {:?} lines {} runs {} unassigned {} occupied {}",
                paragraph.id,
                (
                    paragraph.region.left,
                    paragraph.region.bottom,
                    paragraph.region.right,
                    paragraph.region.top
                ),
                lines.len(),
                total_runs,
                unassigned_runs.len(),
                cell_runs.iter().filter(|runs| !runs.is_empty()).count()
            );
        }
        // A paragraph whose runs all fall into ONE cell gains nothing from
        // the rewrite (it would re-flow inside a box the line anchoring
        // already reproduces); chart tick labels inside a plot-derived
        // grid hit this case and stay untouched.
        let occupied = cell_runs.iter().filter(|runs| !runs.is_empty()).count();
        if occupied < 2 || total_runs == 0 {
            out_paragraphs.push(paragraph);
            out_lines.push(lines);
            continue;
        }
        // Only MULTI-LINE cells become cell paragraphs: their content must
        // be translated as one unit.  A single-line cell keeps the original
        // per-line segment emission, whose source anchors reproduce the
        // cell exactly (a re-flow would only add error).
        let mut multi_line: Vec<bool> = vec![false; grid.cells.len()];
        for (index, runs) in cell_runs.iter().enumerate() {
            let mut baselines: Vec<f64> = runs.iter().map(|(baseline, _)| *baseline).collect();
            baselines.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            baselines.dedup_by(|a, b| (*a - *b).abs() < 0.01);
            multi_line[index] = baselines.len() >= 2;
        }
        if !multi_line.iter().any(|multi| *multi) {
            out_paragraphs.push(paragraph);
            out_lines.push(lines);
            continue;
        }
        // Everything not belonging to a multi-line cell stays in the
        // residual paragraph: the single-line cells keep their in-row
        // segment anchors, grid misses keep their own lines.
        let mut residual_runs: Vec<(f64, SourceRun)> = unassigned_runs;
        for (index, runs) in cell_runs.iter().enumerate() {
            if !multi_line[index] {
                residual_runs.extend(runs.iter().cloned());
            }
        }
        let mut cell_indexes: Vec<usize> = (0..grid.cells.len()).collect();
        // Reading order: row-major by cell top, then left.
        cell_indexes.sort_by(|a, b| {
            let (a, b) = (&grid.cells[*a], &grid.cells[*b]);
            b.top.cmp(&a.top).then_with(|| a.left.cmp(&b.left))
        });
        let mut replaced = false;
        for index in cell_indexes {
            if !multi_line[index] {
                continue;
            }
            let runs = std::mem::take(&mut cell_runs[index]);
            if runs.is_empty() {
                continue;
            }
            let cell = grid.cells[index];
            // Rebuild the cell's visual lines: group runs by source
            // baseline (descending), preserving the source x order.
            let mut rows: Vec<(f64, Vec<SourceRun>)> = Vec::new();
            for (baseline, run) in &runs {
                match rows
                    .iter_mut()
                    .find(|(existing, _)| (*existing - baseline).abs() < 0.01)
                {
                    Some((_, row)) => row.push(run.clone()),
                    None => rows.push((*baseline, vec![run.clone()])),
                }
            }
            rows.sort_by(|(a, _), (b, _)| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
            let mut cell_lines: Vec<SourceLine> = Vec::new();
            let mut merged_text = String::new();
            for (baseline, mut row) in rows {
                row.sort_by(|a, b| {
                    a.x_pt
                        .partial_cmp(&b.x_pt)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                let mut text = String::new();
                for run in &row {
                    let piece = run.text.trim_end();
                    if piece.is_empty() {
                        continue;
                    }
                    if !text.is_empty() && !text.ends_with(' ') && !piece.starts_with(' ') {
                        text.push(' ');
                    }
                    text.push_str(piece);
                }
                if text.is_empty() {
                    continue;
                }
                if !merged_text.is_empty() {
                    merged_text.push(' ');
                }
                merged_text.push_str(&text);
                let first_font = row.first().expect("non-empty row").font.clone();
                let first_x = row.first().expect("non-empty row").x_pt;
                let source_line = lines
                    .iter()
                    .find(|line| (line.baseline_pt - baseline).abs() < 0.01);
                let run_size = row
                    .first()
                    .map(|run| run.size_pt)
                    .filter(|size| *size > 0.0)
                    .or_else(|| source_line.map(|line| line.size_pt))
                    .unwrap_or(paragraph.size_pt);
                cell_lines.push(SourceLine {
                    text: text.clone(),
                    x_pt: first_x,
                    baseline_pt: baseline,
                    width_pt: (cell.right - cell.left) as f64 / PT,
                    segments: Vec::new(),
                    fill_rgb: source_line.map(|line| line.fill_rgb).unwrap_or([0, 0, 0]),
                    runs_typography: row,
                    font: first_font,
                    span_text: String::new(),
                    style_spans: Vec::new(),
                    words: Vec::new(),
                    orientation_deg: source_line.map(|line| line.orientation_deg).unwrap_or(0),
                    italic_angle_deg: source_line.map(|line| line.italic_angle_deg).unwrap_or(0.0),
                    size_pt: run_size,
                });
            }
            if cell_lines.is_empty() {
                continue;
            }
            // Horizontal padding keeps text off the rules; the vertical
            // inset stays tiny — the inter-rule space IS the cell height.
            let inset_x = 2.0 * PT;
            let inset_y = 0.5 * PT;
            let region = Rect {
                left: cell.left + inset_x as Coord,
                bottom: cell.bottom + inset_y as Coord,
                right: (cell.right - inset_x as Coord).max(cell.left + 1),
                top: (cell.top - inset_y as Coord).max(cell.bottom + 1),
            };
            // Rows joined by a space: the cell is ONE translation unit, so
            // its text reads as one sentence ("Header First", not
            // "HeaderFirst").
            out_paragraphs.push(SourceParagraph {
                id: next_id,
                region,
                size_pt: paragraph.size_pt,
                class: SemClass::TableCell,
                text: merged_text.clone(),
                line_anchored: false,
                has_vertical_line: false,
            });
            let grid_cell = grid.cells[index];
            assignments.push(CellSlotAssignment {
                paragraph_id: next_id,
                grid: grid_index as u32,
                row: grid_cell.row,
                column: grid_cell.column,
                row_span: grid_cell.row_span,
                col_span: grid_cell.col_span,
                header: grid_cell.header,
            });
            next_id += 1;
            out_lines.push(cell_lines);
            replaced = true;
        }
        // Runs outside multi-line cells (single-line cells, grid misses)
        // stay in a residual paragraph with the ORIGINAL treatment: the
        // source lines keep their per-cell segments, so the line-anchored
        // emission reproduces them at their own anchors.
        if !residual_runs.is_empty() {
            let mut residual_rows: Vec<(f64, Vec<SourceRun>)> = Vec::new();
            for (baseline, run) in &residual_runs {
                match residual_rows
                    .iter_mut()
                    .find(|(existing, _)| (*existing - baseline).abs() < 0.01)
                {
                    Some((_, row)) => row.push(run.clone()),
                    None => residual_rows.push((*baseline, vec![run.clone()])),
                }
            }
            residual_rows
                .sort_by(|(a, _), (b, _)| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
            let mut residual_lines: Vec<SourceLine> = Vec::new();
            let mut left = Coord::MAX;
            let mut right = Coord::MIN;
            let mut bottom = Coord::MAX;
            let mut top = Coord::MIN;
            let line_size = lines
                .first()
                .map(|line| line.size_pt)
                .unwrap_or(paragraph.size_pt)
                .max(1.0);
            let two_em = line_size * 2.0;
            let space_em = line_size * 0.2;
            for (baseline, mut row) in residual_rows {
                row.sort_by(|a, b| {
                    a.x_pt
                        .partial_cmp(&b.x_pt)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                // Rebuild the row's cell segments with the same 2 em split
                // the page builder uses, now with real run advances.
                let mut segments: Vec<SourceSeg> = Vec::new();
                for run in &row {
                    match segments.last_mut() {
                        Some(segment) if run.x_pt - (segment.x_pt + segment.width_pt) < two_em => {
                            if run.x_pt - (segment.x_pt + segment.width_pt) >= space_em
                                && !segment.text.ends_with(' ')
                            {
                                segment.text.push(' ');
                            }
                            segment.text.push_str(&run.text);
                            segment.width_pt = run.x_pt + run.advance_pt - segment.x_pt;
                        }
                        _ => segments.push(SourceSeg {
                            text: run.text.clone(),
                            x_pt: run.x_pt,
                            width_pt: run.advance_pt.max(0.0),
                        }),
                    }
                }
                if segments.len() < 2 {
                    segments.clear();
                }
                let mut text = String::new();
                for segment in &segments {
                    text.push_str(&segment.text);
                }
                if text.is_empty() {
                    for run in &row {
                        if !text.is_empty() && !text.ends_with(' ') && !run.text.starts_with(' ') {
                            text.push(' ');
                        }
                        text.push_str(run.text.trim_end());
                    }
                }
                if text.is_empty() {
                    continue;
                }
                let first = row.first().expect("non-empty row").clone();
                let last_x = row
                    .iter()
                    .map(|run| run.x_pt + run.advance_pt)
                    .fold(first.x_pt, f64::max);
                left = left.min((first.x_pt * PT) as Coord);
                right = right.max((last_x * PT) as Coord);
                bottom = bottom.min(((baseline - line_size * 0.25) * PT) as Coord);
                top = top.max(((baseline + line_size * 0.9) * PT) as Coord);
                let source_line = lines
                    .iter()
                    .find(|line| (line.baseline_pt - baseline).abs() < 0.01);
                let run_size = row
                    .first()
                    .map(|run| run.size_pt)
                    .filter(|size| *size > 0.0)
                    .or_else(|| source_line.map(|line| line.size_pt))
                    .unwrap_or(line_size);
                residual_lines.push(SourceLine {
                    text,
                    x_pt: first.x_pt,
                    baseline_pt: baseline,
                    width_pt: last_x - first.x_pt,
                    segments,
                    fill_rgb: source_line.map(|line| line.fill_rgb).unwrap_or([0, 0, 0]),
                    runs_typography: row,
                    font: first.font.clone(),
                    span_text: String::new(),
                    style_spans: Vec::new(),
                    words: Vec::new(),
                    orientation_deg: source_line.map(|line| line.orientation_deg).unwrap_or(0),
                    italic_angle_deg: source_line.map(|line| line.italic_angle_deg).unwrap_or(0.0),
                    size_pt: run_size,
                });
            }
            if !residual_lines.is_empty() {
                let residual_text = residual_lines
                    .iter()
                    .map(|line| line.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                out_paragraphs.push(SourceParagraph {
                    id: next_id,
                    region: Rect {
                        left: left.min(right - 1),
                        bottom: bottom.min(top - 1),
                        right,
                        top,
                    },
                    size_pt: paragraph.size_pt,
                    class: paragraph.class,
                    text: residual_text.clone(),
                    line_anchored: true,
                    has_vertical_line: false,
                });
                next_id += 1;
                out_lines.push(residual_lines);
                replaced = true;
            }
        }
        if !replaced {
            out_paragraphs.push(paragraph);
            out_lines.push(lines);
        }
    }
    ((out_paragraphs, out_lines), assignments)
}

/// One page of source facts: its index, size, paragraphs and the lines
/// aligned with them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SourcePage {
    pub index: u32,
    pub size: [Coord; 2],
    pub paragraphs: Vec<SourceParagraph>,
    pub lines: Vec<Vec<SourceLine>>,
}

/// The output of [TransDoc::split_cell_units]: the authored units plus the
/// split paragraphs and realigned source lines the write path consumes for
/// one more step of the migration.
#[derive(Clone, Debug, Default)]
pub struct SplitCells {
    pub doc: TransDoc,
    pub paragraphs: Vec<Vec<SourceParagraph>>,
    pub lines: Vec<Vec<Vec<SourceLine>>>,
}

impl TransDoc {
    /// Split covered table paragraphs into cell units.
    ///
    /// The split runs once per page on the source paragraphs and lines, and
    /// its output IS the Trans layer: each cell becomes its own unit (with its
    /// page-wide id, cell slot and word slots), with the residual runs left as
    /// a unit of their own.  The split paragraphs and realigned lines are
    /// returned alongside, because the renderer still needs the line-rich
    /// SourceLine payload.
    pub fn split_cell_units(pages: &[SourcePage], grids_by_page: &[Vec<TableGrid>]) -> SplitCells {
        let mut all_grids: Vec<TableGrid> = Vec::new();
        let mut out_paragraphs: Vec<Vec<SourceParagraph>> = Vec::with_capacity(pages.len());
        let mut out_lines: Vec<Vec<Vec<SourceLine>>> = Vec::with_capacity(pages.len());
        let mut units: Vec<TransUnit> = Vec::new();
        for (page_position, page) in pages.iter().enumerate() {
            let grids = grids_by_page
                .get(page_position)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let grid_base = all_grids.len() as u32;
            all_grids.extend(grids.iter().cloned());
            let lines_in = page.lines.clone();
            let (paragraphs, lines, slots) = if grids.is_empty() {
                (page.paragraphs.clone(), lines_in, Vec::new())
            } else {
                let ((paragraphs, lines), slots) =
                    apply_cell_grids_tracked(grids, page.paragraphs.clone(), lines_in);
                (paragraphs, lines, slots)
            };
            let by_id: std::collections::HashMap<u32, CellSlotAssignment> = slots
                .iter()
                .map(|assignment| (assignment.paragraph_id, *assignment))
                .collect();
            for (paragraph_position, paragraph) in paragraphs.iter().enumerate() {
                let lines = lines.get(paragraph_position);
                let mut unit = unit_from_source(page.index, paragraph, lines);
                if let Some(assignment) = by_id.get(&paragraph.id) {
                    unit.cell = Some(CellSlot {
                        grid: grid_base + assignment.grid,
                        row: assignment.row,
                        column: assignment.column,
                        row_span: assignment.row_span,
                        col_span: assignment.col_span,
                        header: assignment.header,
                    });
                }
                units.push(unit);
            }
            out_paragraphs.push(paragraphs);
            out_lines.push(lines);
        }
        SplitCells {
            doc: TransDoc {
                units,
                grids: all_grids,
                pairs: Vec::new(),
                target_language: None,
            },
            paragraphs: out_paragraphs,
            lines: out_lines,
        }
    }
}

fn unit_from_source(
    page: u32,
    paragraph: &SourceParagraph,
    lines: Option<&Vec<SourceLine>>,
) -> TransUnit {
    TransUnit {
        id: paragraph.id,
        page,
        regions: Vec::new(),
        node: None,
        kind: unit_kind(paragraph.class),
        size: paragraph.size_pt,
        source: TaggedText {
            plain: paragraph.text.clone(),
            ..TaggedText::default()
        },
        target: None,
        style: CharStyle::default(),
        constraints: layout_box(paragraph.region),
        status: UnitStatus::Pending,
        continuation: None,
        policy: policy_for(paragraph.class),
        provenance: vec![SourceRef {
            provider: "torcular-source".to_string(),
            page,
            ..SourceRef::default()
        }],
        word_slots: lines
            .map(|lines| slots_for_lines(lines))
            .unwrap_or_default(),
        cell: None,
        line_anchored: paragraph.line_anchored,
        vertical: paragraph.has_vertical_line,
        breadcrumbs: Vec::new(),
        token_estimate: None,
    }
}

fn unit_kind(class: SemClass) -> UnitKind {
    match class {
        SemClass::Body => UnitKind::Paragraph,
        SemClass::Heading => UnitKind::Heading,
        SemClass::Caption => UnitKind::Caption,
        SemClass::Footnote => UnitKind::Footnote,
        SemClass::Header => UnitKind::Header,
        SemClass::Footer => UnitKind::Footer,
        SemClass::Formula => UnitKind::Formula,
        SemClass::Table | SemClass::TableCell => UnitKind::TableCell,
        SemClass::ListItem => UnitKind::ListItem,
        SemClass::Reference => UnitKind::Reference,
        SemClass::Code => UnitKind::Code,
        SemClass::Abandon => UnitKind::Other,
    }
}

fn policy_for(class: SemClass) -> Policy {
    match class {
        SemClass::Header | SemClass::Footer => Policy {
            action: PolicyAction::Skip,
            reason: Some("page furniture".to_string()),
        },
        SemClass::Formula | SemClass::Code | SemClass::Abandon => Policy {
            action: PolicyAction::Skip,
            reason: Some("non-translatable source".to_string()),
        },
        SemClass::Table => Policy {
            action: PolicyAction::Skip,
            reason: Some("table needs a cell split".to_string()),
        },
        _ => Policy {
            action: PolicyAction::Translate,
            reason: None,
        },
    }
}

fn layout_box(region: Rect) -> LayoutBox {
    let micro = MICRO_POINTS_PER_POINT as f64;
    LayoutBox {
        rect: crate::geometry::Rect::new(
            region.left as f64 / micro,
            region.bottom as f64 / micro,
            region.right as f64 / micro,
            region.top as f64 / micro,
        ),
        ..LayoutBox::default()
    }
}

fn slots_for_lines(lines: &[SourceLine]) -> Vec<Vec<WordSlot>> {
    lines
        .iter()
        .map(|line| {
            line.words
                .iter()
                .map(|word| WordSlot {
                    text: word.text.clone(),
                    x_pt: word.x_pt,
                    width_pt: word.width_pt,
                    bold: word.bold,
                    italic: word.italic,
                    fill_rgb: word.fill_rgb,
                    font: word.font.clone(),
                    size_pt: word.size_pt,
                    baseline_pt: word.baseline_pt,
                    mixed: word.mixed,
                    glyphs: word
                        .glyphs
                        .iter()
                        .map(|glyph| WordGlyph {
                            text: glyph.text.clone(),
                            x_pt: glyph.x_pt,
                            y_pt: glyph.y_pt,
                            advance_pt: glyph.advance_pt,
                        })
                        .collect(),
                })
                .collect()
        })
        .collect()
}
