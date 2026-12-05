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

    /// The full bridge: paragraph units, word slots AND table grids.
    ///
    /// The grids are stored in page order on the TransDoc and every cell
    /// paragraph's unit carries its row/column slot, so the write path can
    /// reflow a cell without consulting the legacy paragraph list.
    #[must_use]
    pub fn from_doc_ir_with_lines_and_grids(
        ir: &DocIr,
        page_lines: &[Vec<Vec<SourceLine>>],
        grids_by_page: &[Vec<TableGrid>],
        assignments: &[CellSlotAssignment],
    ) -> Self {
        let mut trans = Self::from_doc_ir_with_lines(ir, page_lines);
        // Flatten the per-page grids; remember where each page starts so a
        // page-local grid index can be rebased onto the document list.  The
        // map is keyed by the page's own index (1-based on real documents),
        // not by its position in the slice.
        let mut page_offsets: std::collections::HashMap<u32, u32> =
            std::collections::HashMap::with_capacity(grids_by_page.len());
        let mut offset = 0u32;
        for (page, grids) in ir.pages.iter().zip(grids_by_page) {
            page_offsets.insert(page.index, offset);
            offset += grids.len() as u32;
            trans.grids.extend(grids.iter().cloned());
        }
        if assignments.is_empty() {
            return trans;
        }
        let by_id: std::collections::HashMap<u32, CellSlotAssignment> = assignments
            .iter()
            .map(|assignment| (assignment.paragraph_id, *assignment))
            .collect();
        for unit in &mut trans.units {
            let Some(assignment) = by_id.get(&unit.id) else {
                continue;
            };
            let base = page_offsets.get(&unit.page).copied().unwrap_or(0);
            unit.cell = Some(CellSlot {
                grid: base + assignment.grid,
                row: assignment.row,
                column: assignment.column,
                row_span: assignment.row_span,
                col_span: assignment.col_span,
                header: assignment.header,
            });
        }
        trans
    }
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
        SemClass::Table => UnitKind::TableCell,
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
