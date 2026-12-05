//! Bridge from the legacy DocIr paragraphs to the new TransDoc units.
//!
//! The legacy builder still supplies word slots, table grids and page plans;
//! this adapter exposes the same paragraphs as TransUnits so the new
//! semantic/placement path can be compared and migrated paragraph by paragraph.

use crate::doc_ir::{
    CellSlotAssignment, DocIr, Paragraph, ParagraphStatus, Placeholder as LegacyPlaceholder,
    SegText as LegacySegText, SemClass, SourceLine, SourceWord, TableGrid,
};
use crate::translate::{
    CellSlot, LayoutBox, OverflowPolicy, Placeholder, PlaceholderKind, Policy, PolicyAction,
    TaggedText, TransDoc, TransUnit, UnitId, UnitKind, UnitStatus, WordGlyph, WordSlot,
};
use crate::visual::{CharStyle, SourceRef, TextAlign, WritingMode};
use torcular_layout::{LayoutPage, MICRO_POINTS_PER_POINT};

impl TransDoc {
    /// Project every legacy paragraph into a translation unit.
    ///
    /// This is a compatibility view: word slots, table grids, line anchoring and
    /// page pairs remain in DocIr; the unit keeps the semantic class, source and
    /// target text, placeholders, nominal size and region constraints.
    #[must_use]
    pub fn from_doc_ir(ir: &DocIr) -> Self {
        let mut units = Vec::new();
        for page in &ir.pages {
            for paragraph in &page.paragraphs {
                units.push(unit_from_paragraph(ir, page.index, paragraph));
            }
        }
        Self {
            units,
            grids: Vec::new(),
            pairs: Vec::new(),
            target_language: None,
        }
    }

    /// Build the legacy paragraph IR from reader pages, then expose it as units.
    ///
    /// This is the one-call bridge used while the paragraph builder is migrated.
    #[must_use]
    pub fn from_layout_pages<'a>(
        pages: impl IntoIterator<Item = &'a LayoutPage>,
        heights_pt: &[f64],
    ) -> Self {
        Self::from_doc_ir(&DocIr::from_layout_pages(pages, heights_pt))
    }

    /// Attach the per-line word slots to the units built by this bridge.
    ///
    /// The source lines stay beside the paragraph in the legacy plan; this
    /// copies only the word-slot data into the Trans layer.
    #[must_use]
    pub fn from_doc_ir_with_lines(
        ir: &DocIr,
        page_lines: &[Vec<Vec<SourceLine>>],
    ) -> Self {
        let mut trans = Self::from_doc_ir(ir);
        let mut index = 0usize;
        for (page_index, page) in ir.pages.iter().enumerate() {
            for paragraph_index in 0..page.paragraphs.len() {
                if let Some(lines) = page_lines
                    .get(page_index)
                    .and_then(|paragraphs| paragraphs.get(paragraph_index))
                {
                    trans.units[index].word_slots = lines
                        .iter()
                        .map(|line| line.words.iter().map(word_slot).collect())
                        .collect();
                }
                index += 1;
            }
        }
        trans
    }

    /// Split covered table paragraphs into cell units.
    ///
    /// The split runs ONCE per page on the legacy paragraphs and lines, and
    /// its output IS the Trans layer: each cell becomes its own unit (with
    /// its page-wide id, cell slot and word slots), with the residual runs
    /// left as a unit of their own.  The split paragraphs and realigned
    /// lines are returned alongside, because the write path still needs the
    /// line-rich SourceLine payload until unit lines exist.
    #[must_use]
    pub fn split_cell_units(
        ir: &DocIr,
        page_lines: &[Vec<Vec<SourceLine>>],
        grids_by_page: &[Vec<TableGrid>],
    ) -> SplitCells {
        let mut all_grids: Vec<TableGrid> = Vec::new();
        let mut out_paragraphs: Vec<Vec<Paragraph>> = Vec::with_capacity(ir.pages.len());
        let mut out_lines: Vec<Vec<Vec<SourceLine>>> = Vec::with_capacity(ir.pages.len());
        let mut units: Vec<TransUnit> = Vec::new();
        for (page_position, page) in ir.pages.iter().enumerate() {
            let grids = grids_by_page
                .get(page_position)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let grid_base = all_grids.len() as u32;
            all_grids.extend(grids.iter().cloned());
            let lines_in = page_lines.get(page_position).cloned().unwrap_or_default();
            let (paragraphs, lines, slots) = if grids.is_empty() {
                (page.paragraphs.clone(), lines_in, Vec::new())
            } else {
                // Placeholder ids restart on every page, matching the write
                // builder's per-page counter.
                let mut next_placeholder = 0u32;
                let ((paragraphs, lines), slots) = crate::doc_ir::apply_cell_grids_tracked(
                    grids,
                    page.paragraphs.clone(),
                    lines_in,
                    &mut next_placeholder,
                );
                (paragraphs, lines, slots)
            };
            let by_id: std::collections::HashMap<u32, CellSlotAssignment> = slots
                .iter()
                .map(|assignment| (assignment.paragraph_id, *assignment))
                .collect();
            for (paragraph_position, paragraph) in paragraphs.iter().enumerate() {
                let mut unit = unit_from_paragraph(ir, page.index, paragraph);
                if let Some(lines) = lines.get(paragraph_position) {
                    unit.word_slots = slots_for_lines(lines);
                }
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

    /// Refresh unit targets and status from the legacy paragraphs.
    ///
    /// Until translation is applied to the units themselves, the paragraph
    /// list remains the carrier of the translated text; this copies it over
    /// so continuation detection and staged inventories see it.  Continuation
    /// units (which have no paragraph) are left untouched.
    pub fn sync_targets(&mut self, ir: &DocIr) {
        let by_id: std::collections::HashMap<u32, &Paragraph> = ir
            .pages
            .iter()
            .flat_map(|page| page.paragraphs.iter())
            .map(|paragraph| (paragraph.id, paragraph))
            .collect();
        for unit in &mut self.units {
            let Some(paragraph) = by_id.get(&unit.id) else {
                continue;
            };
            unit.target = paragraph.translation.as_ref().map(tagged_text);
            unit.status = match paragraph.status {
                ParagraphStatus::Pending => UnitStatus::Pending,
                ParagraphStatus::Translated | ParagraphStatus::OverflowContinued => {
                    UnitStatus::Translated
                }
                ParagraphStatus::Untranslated => UnitStatus::Skipped,
            };
        }
    }
}

/// The output of [TransDoc::split_cell_units]: the authored units plus the
/// split paragraphs and realigned source lines the write path consumes for
/// one more step of the migration.
#[derive(Clone, Debug, Default)]
pub struct SplitCells {
    pub doc: TransDoc,
    pub paragraphs: Vec<Vec<Paragraph>>,
    pub lines: Vec<Vec<Vec<SourceLine>>>,
}

fn slots_for_lines(lines: &[SourceLine]) -> Vec<Vec<WordSlot>> {
    lines
        .iter()
        .map(|line| line.words.iter().map(word_slot).collect())
        .collect()
}

fn word_slot(word: &SourceWord) -> WordSlot {
    WordSlot {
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
    }
}

fn unit_from_paragraph(ir: &DocIr, page: u32, paragraph: &Paragraph) -> TransUnit {
    let kind = unit_kind(paragraph.class);
    let policy = policy_for(paragraph.class);
    let status = match paragraph.status {
        ParagraphStatus::Pending => UnitStatus::Pending,
        ParagraphStatus::Translated | ParagraphStatus::OverflowContinued => {
            UnitStatus::Translated
        }
        ParagraphStatus::Untranslated => UnitStatus::Skipped,
    };
    let source = tagged_text(&paragraph.text);
    let target = paragraph.translation.as_ref().map(tagged_text);
    let size = paragraph.size_pt;
    TransUnit {
        id: paragraph.id as UnitId,
        page,
        regions: Vec::new(),
        node: None,
        kind,
        size,
        source,
        target,
        style: CharStyle::default(),
        constraints: layout_box(paragraph.region),
        status,
        continuation: None,
        policy,
        provenance: vec![SourceRef {
            provider: "torcular-doc-ir".to_string(),
            page,
            ..SourceRef::default()
        }],
        word_slots: Vec::new(),
        cell: None,
        line_anchored: paragraph.line_anchored,
        vertical: paragraph.has_vertical_line,
        breadcrumbs: Vec::new(),
        token_estimate: None,
    }
}

fn tagged_text(text: &LegacySegText) -> TaggedText {
    let mut plain = String::new();
    let mut placeholders = Vec::new();
    for segment in &text.segments {
        match segment {
            crate::doc_ir::Seg::Text(value) => plain.push_str(value),
            crate::doc_ir::Seg::Placeholder(placeholder) => {
                placeholders.push(placeholder_from_legacy(placeholder, &plain));
            }
        }
    }
    TaggedText {
        plain,
        spans: Vec::new(),
        placeholders,
    }
}

fn placeholder_from_legacy(placeholder: &LegacyPlaceholder, plain: &str) -> Placeholder {
    Placeholder {
        id: placeholder.id,
        kind: placeholder_kind(placeholder),
        text: placeholder.text.clone(),
        offset: plain.chars().count() as u32,
        source: SourceRef::default(),
    }
}

fn placeholder_kind(placeholder: &LegacyPlaceholder) -> PlaceholderKind {
    match placeholder.kind {
        crate::doc_ir::PlaceholderKind::Formula => PlaceholderKind::Formula,
        crate::doc_ir::PlaceholderKind::Citation => PlaceholderKind::Citation,
        crate::doc_ir::PlaceholderKind::Code => PlaceholderKind::Code,
        crate::doc_ir::PlaceholderKind::Number | crate::doc_ir::PlaceholderKind::Custom => {
            PlaceholderKind::Other
        }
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
        // A whole Table paragraph has no cell split; its text is not a unit.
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

fn layout_box(region: torcular_layout::Rect) -> LayoutBox {
    let micro = MICRO_POINTS_PER_POINT as f64;
    LayoutBox {
        rect: crate::geometry::Rect::new(
            region.left as f64 / micro,
            region.bottom as f64 / micro,
            region.right as f64 / micro,
            region.top as f64 / micro,
        ),
        frame: crate::geometry::Affine::IDENTITY,
        align: TextAlign::Left,
        direction: WritingMode::Horizontal,
        leading: 0.0,
        min_size: None,
        max_size: None,
        overflow: OverflowPolicy::Shrink,
    }
}
