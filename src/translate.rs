use serde::{Deserialize, Serialize};

use crate::geometry::{Affine, Pt, Rect};
use crate::provider::TranslationProvider;
use crate::semantic::NodeId;
use crate::visual::{CharStyle, RegionId, SourceRef, StyleSpan, TextAlign, WritingMode};

pub type UnitId = u32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitKind {
    #[default]
    Paragraph,
    Heading,
    Caption,
    Footnote,
    Reference,
    ListItem,
    TableCell,
    Formula,
    Code,
    Header,
    Footer,
    PageNumber,
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaceholderKind {
    #[default]
    Formula,
    Citation,
    Code,
    Image,
    Link,
    Other,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Placeholder {
    pub id: u32,
    pub kind: PlaceholderKind,
    /// Verbatim source fragment (what Keep re-renders).
    pub text: String,
    /// Character offset in the surrounding plain text where the fragment
    /// belongs.  The source builder fills it; a target translator preserves
    /// it so the overlay can stitch the text back together.
    #[serde(default)]
    pub offset: u32,
    pub source: SourceRef,
}

/// One glyph of a source word slot, in page points.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WordGlyph {
    pub text: String,
    pub x_pt: f64,
    pub y_pt: f64,
    pub advance_pt: f64,
}

/// One source word slot: a word-preserving translation is placed token by
/// token at these x positions and ink widths.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WordSlot {
    pub text: String,
    pub x_pt: f64,
    pub width_pt: f64,
    pub bold: bool,
    pub italic: bool,
    pub fill_rgb: [u8; 3],
    pub font: String,
    pub size_pt: f64,
    pub baseline_pt: f64,
    /// The word spans more than one style; it cannot be a single styled token.
    pub mixed: bool,
    pub glyphs: Vec<WordGlyph>,
}

/// One explicit source→target pair from the staged translation chain,
/// keyed by unit id.  The source is carried for verification only.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TargetPair {
    pub id: UnitId,
    #[serde(default)]
    pub source: String,
    pub target: String,
}

/// What [`TransDoc::import_targets`] accepted, skipped or never saw.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ImportReport {
    /// Units that received their target.
    pub applied: usize,
    /// Translatable units with no target in the file (or an empty one).
    pub missing: usize,
    /// Pair ids that matched no unit.
    pub unknown_ids: Vec<UnitId>,
    /// Units left untranslated because their text carries placeholders: an
    /// explicit string cannot be split around them without an alignment.
    pub placeholder_skipped: Vec<UnitId>,
    /// Pairs that named a unit the policy does not translate.
    pub policy_skipped: usize,
}

/// Text in translation order, plus style spans and non-text placeholders.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TaggedText {
    pub plain: String,
    pub spans: Vec<StyleSpan>,
    pub placeholders: Vec<Placeholder>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverflowPolicy {
    #[default]
    Shrink,
    Expand,
    Page,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayoutBox {
    pub rect: Rect,
    /// Unit-local (x right, y down) to page space.
    pub frame: Affine,
    pub align: TextAlign,
    pub direction: WritingMode,
    pub leading: Pt,
    pub min_size: Option<Pt>,
    pub max_size: Option<Pt>,
    pub overflow: OverflowPolicy,
}

impl Default for LayoutBox {
    fn default() -> Self {
        Self {
            rect: Rect::ZERO,
            frame: Affine::IDENTITY,
            align: TextAlign::Left,
            direction: WritingMode::Horizontal,
            leading: 0.0,
            min_size: None,
            max_size: None,
            overflow: OverflowPolicy::Shrink,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyAction {
    #[default]
    Translate,
    Keep,
    Skip,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Policy {
    pub action: PolicyAction,
    pub reason: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitStatus {
    #[default]
    Pending,
    Translated,
    Reviewed,
    Failed,
    Skipped,
}

/// Where a table-cell unit sits in its grid.  A cell unit is ONE
/// translation unit covering the whole cell box, so the row/column position
/// (and the merge span, when a structure model knows it) travels with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellSlot {
    /// Index into the page's grid list.
    #[serde(default)]
    pub grid: u32,
    #[serde(default)]
    pub row: u32,
    #[serde(default)]
    pub column: u32,
    #[serde(default = "one_span")]
    pub row_span: u32,
    #[serde(default = "one_span")]
    pub col_span: u32,
    #[serde(default)]
    pub header: bool,
}

fn one_span() -> u32 {
    1
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TransUnit {
    pub id: UnitId,
    pub page: u32,
    /// Source regions (or one region plus a sub-rect) this unit covers.
    pub regions: Vec<RegionId>,
    /// The semantic node this unit projects, when the unit came from one.
    #[serde(default)]
    pub node: Option<NodeId>,
    pub kind: UnitKind,
    /// Nominal source size in points; placement may override it.
    #[serde(default)]
    pub size: Pt,
    pub source: TaggedText,
    pub target: Option<TaggedText>,
    pub style: CharStyle,
    pub constraints: LayoutBox,
    pub status: UnitStatus,
    /// Continuation across columns/pages, if any.
    pub continuation: Option<UnitId>,
    pub policy: Policy,
    pub provenance: Vec<SourceRef>,
    /// Per source line, the word slots the translated tokens mirror.
    #[serde(default)]
    pub word_slots: Vec<Vec<WordSlot>>,
    /// Set when this unit IS a table cell (one cell = one translation unit).
    #[serde(default)]
    pub cell: Option<CellSlot>,
    /// The source geometry suggests anchoring each source line (table-body
    /// shape); the typesetter emits line by line instead of re-flowing.
    #[serde(default)]
    pub line_anchored: bool,
    /// A member source line is vertical/rotated: horizontal anchoring does
    /// not apply and the unit must stay on the reflow path.
    #[serde(default)]
    pub vertical: bool,
    /// Heading breadcrumbs for translation chunking.
    #[serde(default)]
    pub breadcrumbs: Vec<String>,
    /// Approximate token count for provider batching.
    #[serde(default)]
    pub token_estimate: Option<u32>,
}

/// One overflow continuation: the extra source/translation page pair the
/// write pass appends after the unit's own pair.  The pair is planned in the
/// Trans layer; page emission (fonts, resources) stays a write concern.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ContinuationPair {
    /// Source page the pair is inserted after (the page's own number).
    pub page: u32,
    /// The unit whose translation did not fit its box.
    pub unit: UnitId,
    /// The continuation unit holding the remainder.
    pub continuation: UnitId,
    /// Verbatim source tail texts shown on the left page.
    pub source_lines: Vec<String>,
    /// Wrapped remainder lines shown on the right page.
    pub target_lines: Vec<String>,
    pub left_label: String,
    pub right_label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TransDoc {
    pub units: Vec<TransUnit>,
    /// Table grids seen on the pages, in page order.  A cell unit's
    /// CellSlot.grid indexes this list.
    #[serde(default)]
    pub grids: Vec<crate::grid::TableGrid>,
    /// Overflow follow-up pairs, in emission order.
    #[serde(default)]
    pub pairs: Vec<ContinuationPair>,
    pub target_language: Option<String>,
}

impl TransDoc {
    /// Append a continuation for an overflowed unit.
    ///
    /// The remainder becomes a real unit (linked from the original through
    /// TransUnit.continuation), and the page pair that carries it is recorded
    /// on the document.  Returns the continuation unit id, or None when the
    /// unit is unknown.
    pub fn push_overflow_continuation(
        &mut self,
        unit: UnitId,
        page: u32,
        source_lines: Vec<String>,
        target_lines: Vec<String>,
        left_label: String,
        right_label: String,
    ) -> Option<UnitId> {
        let index = self
            .units
            .iter()
            .position(|candidate| candidate.id == unit)?;
        let mut continuation = self.units[index].clone();
        let id = self
            .units
            .iter()
            .map(|candidate| candidate.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        continuation.id = id;
        continuation.source = TaggedText {
            plain: source_lines.join(" "),
            ..TaggedText::default()
        };
        continuation.target = Some(TaggedText {
            plain: target_lines.join(" "),
            ..TaggedText::default()
        });
        continuation.status = UnitStatus::Translated;
        continuation.continuation = None;
        continuation.cell = None;
        continuation.word_slots = Vec::new();
        self.units.push(continuation);
        self.units[index].continuation = Some(id);
        self.pairs.push(ContinuationPair {
            page,
            unit,
            continuation: id,
            source_lines,
            target_lines,
            left_label,
            right_label,
        });
        Some(id)
    }

    /// Link cross-page continuations: a unit whose text ends mid-sentence
    /// continues into the first translatable unit of the next page.
    ///
    /// The rule mirrors the line-level detector the write pass used: only
    /// translated units qualify (target present), table cells, code and
    /// formulas never join, and a unit that already carries a continuation
    /// (an overflow pair) is left alone.  Returns the number of links made.
    pub fn link_cross_page_continuations(&mut self) -> usize {
        use std::collections::BTreeMap;
        let overflow_units: std::collections::HashSet<UnitId> =
            self.pairs.iter().map(|pair| pair.continuation).collect();
        let mut pages: BTreeMap<u32, Vec<UnitId>> = BTreeMap::new();
        for unit in &self.units {
            if unit.target.is_none() || unit.continuation.is_some() {
                continue;
            }
            if overflow_units.contains(&unit.id) {
                continue;
            }
            if matches!(
                unit.kind,
                UnitKind::TableCell | UnitKind::Code | UnitKind::Formula
            ) {
                continue;
            }
            pages.entry(unit.page).or_default().push(unit.id);
        }
        let positions: std::collections::HashMap<UnitId, usize> = self
            .units
            .iter()
            .enumerate()
            .map(|(index, unit)| (unit.id, index))
            .collect();
        let page_numbers: Vec<u32> = pages.keys().copied().collect();
        let mut count = 0usize;
        for next_to in page_numbers.windows(2) {
            let (page, next_page) = (next_to[0], next_to[1]);
            if next_page != page.saturating_add(1) {
                continue;
            }
            let Some(&last) = pages.get(&page).and_then(|ids| ids.last()) else {
                continue;
            };
            let Some(&first) = pages.get(&next_page).and_then(|ids| ids.first()) else {
                continue;
            };
            let (Some(&last_index), Some(&first_index)) =
                (positions.get(&last), positions.get(&first))
            else {
                continue;
            };
            if !ends_open(&self.units[last_index].source.plain)
                || !starts_continuation(&self.units[first_index].source.plain)
            {
                continue;
            }
            self.units[last_index].continuation = Some(first);
            count += 1;
        }
        count
    }

    /// Apply a translation provider to every translatable unit.
    ///
    /// Text is translated segment by segment around the unit's placeholders
    /// (formulas, citations), so the provider never sees placeholder text and
    /// the keys match the legacy per-segment scheme.  Overflow continuation
    /// units already hold their remainder and are left alone.
    pub fn translate(&mut self, provider: &mut dyn TranslationProvider) {
        let continuation_units: std::collections::HashSet<UnitId> =
            self.pairs.iter().map(|pair| pair.continuation).collect();
        for unit in &mut self.units {
            if continuation_units.contains(&unit.id) {
                continue;
            }
            if !translatable_kind(unit.kind) || unit.source.plain.trim().is_empty() {
                unit.status = UnitStatus::Skipped;
                continue;
            }
            let (plain, placeholders) = translate_tagged(provider, unit.id, &unit.source);
            if plain.trim().is_empty() {
                unit.status = UnitStatus::Skipped;
            } else {
                unit.target = Some(TaggedText {
                    plain,
                    spans: Vec::new(),
                    placeholders,
                });
                unit.status = UnitStatus::Translated;
            }
        }
    }

    /// Import explicit targets keyed by unit id (the pairs stage).
    ///
    /// Mirrors the legacy paragraph import: policy-skipped units, missing or
    /// empty targets, and units carrying placeholders (an explicit string
    /// cannot be split around them) are reported and left untranslated.
    pub fn import_targets(&mut self, pairs: &[TargetPair]) -> ImportReport {
        use std::collections::{HashMap, HashSet};
        let by_id: HashMap<UnitId, &TargetPair> =
            pairs.iter().map(|pair| (pair.id, pair)).collect();
        let mut report = ImportReport::default();
        let mut seen: HashSet<UnitId> = HashSet::new();
        for unit in &mut self.units {
            seen.insert(unit.id);
            if !translatable_kind(unit.kind) {
                unit.status = UnitStatus::Skipped;
                if by_id.contains_key(&unit.id) {
                    report.policy_skipped += 1;
                }
                continue;
            }
            if unit.source.plain.trim().is_empty() {
                unit.status = UnitStatus::Skipped;
                report.missing += 1;
                continue;
            }
            let Some(pair) = by_id.get(&unit.id).copied() else {
                unit.status = UnitStatus::Skipped;
                report.missing += 1;
                continue;
            };
            if pair.target.trim().is_empty() {
                unit.status = UnitStatus::Skipped;
                report.missing += 1;
                continue;
            }
            if !unit.source.placeholders.is_empty() {
                unit.status = UnitStatus::Skipped;
                report.placeholder_skipped.push(unit.id);
                continue;
            }
            unit.target = Some(TaggedText {
                plain: pair.target.clone(),
                ..TaggedText::default()
            });
            unit.status = UnitStatus::Translated;
            report.applied += 1;
        }
        report.unknown_ids = pairs
            .iter()
            .filter(|pair| !seen.contains(&pair.id))
            .map(|pair| pair.id)
            .collect();
        report
    }
}

fn translatable_kind(kind: UnitKind) -> bool {
    matches!(
        kind,
        UnitKind::Paragraph
            | UnitKind::Heading
            | UnitKind::Caption
            | UnitKind::Footnote
            | UnitKind::ListItem
            | UnitKind::Reference
            | UnitKind::TableCell
    )
}

/// Translate one tagged text around its placeholders.
fn translate_tagged(
    provider: &mut dyn TranslationProvider,
    id: UnitId,
    source: &TaggedText,
) -> (String, Vec<Placeholder>) {
    let chars: Vec<char> = source.plain.chars().collect();
    let mut ordered: Vec<Placeholder> = source.placeholders.clone();
    ordered.sort_by_key(|placeholder| placeholder.offset);
    let mut out = String::new();
    let mut placeholders: Vec<Placeholder> = Vec::with_capacity(ordered.len());
    let mut cursor = 0usize;
    let mut text_runs = 0u32;
    let mut placeholders_seen = 0u32;
    for placeholder in ordered {
        let start = (placeholder.offset as usize).min(chars.len()).max(cursor);
        if start > cursor {
            let segment: String = chars[cursor..start].iter().collect();
            let key = id
                .wrapping_mul(16)
                .wrapping_add(text_runs.wrapping_add(placeholders_seen));
            out.push_str(&provider.translate(key, &segment));
            text_runs += 1;
        }
        placeholders.push(Placeholder {
            offset: out.chars().count() as u32,
            ..placeholder
        });
        placeholders_seen += 1;
        cursor = start;
    }
    if cursor < chars.len() {
        let segment: String = chars[cursor..].iter().collect();
        let key = id
            .wrapping_mul(16)
            .wrapping_add(text_runs.wrapping_add(placeholders_seen));
        out.push_str(&provider.translate(key, &segment));
    }
    (out, placeholders)
}

/// Terminal punctuation: a paragraph whose last prose char carries one of
/// these does NOT continue on the next page.
fn ends_open(text: &str) -> bool {
    text.chars()
        .rev()
        .find(|ch| !ch.is_whitespace())
        .is_none_or(|ch| {
            !matches!(
                ch,
                '.' | '!'
                    | '?'
                    | ':'
                    | ';'
                    | '。'
                    | '！'
                    | '？'
                    | '：'
                    | '；'
                    | '…'
                    | '”'
                    | '」'
                    | '』'
            )
        })
}

/// A continuation starts lowercase / with a digit or an opening bracket;
/// a fresh paragraph starts with a capital, a heading or a bullet.
fn starts_continuation(text: &str) -> bool {
    text.chars().next().is_some_and(|ch| {
        ch.is_lowercase()
            || ch.is_numeric()
            || matches!(ch, '(' | '[' | '{' | '（' | '【' | '「')
            || (ch as u32) >= 0x4E00
    })
}
