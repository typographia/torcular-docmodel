//! Translatable document model (M4).
//!
//! Two layers:
//!
//! - VisualDoc: what is on the page (char/group/region, geometry, paint,
//!   provenance).
//! - TransDoc: what to translate (unit, tagged source, policy, constraints).
//!
//! The types are deliberately independent of PDF, fonts and rendering.  This is
//! a translation-side overlay: the reader's LayoutPage/DisplayList are the
//! primary facts, and an adapter derives VisualDoc from them.  Core reader
//! crates must not depend on this crate.  Typeset and write-back consume
//! placements plus the original source refs.

pub mod analysis;
pub mod attrs;
pub mod grid;
pub mod provider;
pub mod source;
pub mod geometry;
#[cfg(feature = "display-adapter")]
pub mod display;
#[cfg(feature = "layout-adapter")]
pub mod layout;
pub mod semantic;
pub mod placement;
pub mod translate;
pub mod units;
pub mod visual;

pub use analysis::{
    AnalyzedCell, AnalyzedLine, AnalyzedPage, AnalyzedRegion, AnalyzedTable, LayoutAnalysis,
};
pub use attrs::Attrs;
pub use grid::{grid_from_rules, CellBox, GridCell, TableGrid};
pub use source::{
    apply_cell_grids, apply_cell_grids_tracked, build_source_paragraphs, grid_from_rules_and_text,
    protected_spans, CellSlotAssignment, SemClass, SourceGlyph, SourceLine, SourceLineSeed,
    SourcePage, SourceParagraph, SourceRun, SourceSeg, SourceStyleSpan, SourceWord, SplitCells,
};
pub use provider::{MockZhProvider, PerturbationProvider, ShiftMockProvider, TranslationProvider};
pub use geometry::{Affine, Point, Pt, Quad, Rect};
pub use placement::{LinePlacement, UnitPlacement};
pub use translate::{
    ImportReport, LayoutBox, OverflowPolicy, Placeholder, PlaceholderKind, Policy, PolicyAction,
    TaggedText, TargetPair, TransDoc, TransUnit, UnitId, UnitKind, UnitStatus,
};
#[cfg(feature = "display-adapter")]
pub use display::visual_page_with_display;
#[cfg(feature = "layout-adapter")]
pub use layout::{visual_doc, visual_page};

pub use visual::{
    Char, CharStyle, FontFace, FontId, GraphicsKind, GraphicsRef, ImageRef, Justify, PaintCopies,
    Region, RegionId, RegionKind, SourceRef, StyleSpan, TextAlign, TextContent, TextLine,
    VisualDoc, VisualPage, WritingMode,
};
pub use semantic::*;

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_char() -> Char {
        Char {
            unicode: Some('A'),
            code: 65,
            font: 0,
            size: 10.0,
            origin: Point::new(10.0, 20.0),
            advance: Point::new(6.0, 0.0),
            quad: Quad::from_rect(Rect::new(10.0, 18.0, 16.0, 28.0)),
            trf: Affine::IDENTITY,
            style: CharStyle::default(),
            paint: PaintCopies::default(),
            bidi_level: 0,
        }
    }

    fn sample_visual() -> VisualDoc {
        let mut paragraph = Region {
            id: 1,
            parent: None,
            kind: RegionKind::Paragraph,
            bbox: Rect::new(0.0, 0.0, 100.0, 40.0),
            quad: Quad::from_rect(Rect::new(0.0, 0.0, 100.0, 40.0)),
            frame: Affine::IDENTITY,
            reading_order: 0,
            z_order: 0,
            children: vec![2],
            text: Some(TextContent {
                lines: vec![TextLine {
                    bbox: Rect::new(0.0, 0.0, 100.0, 20.0),
                    origin: Point::new(0.0, 10.0),
                    dir: Point::new(1.0, 0.0),
                    chars: vec![sample_char()],
                    justify: Justify::Left,
                }],
                leading: 20.0,
                ..TextContent::default()
            }),
            graphics: None,
            image: None,
            source: SourceRef::default(),
            confidence: 1.0,
            raw_label: Some("paragraph".into()),
            attrs: None,
        };
        let cell = Region {
            id: 2,
            parent: Some(1),
            kind: RegionKind::TableCell,
            bbox: Rect::new(0.0, 20.0, 50.0, 40.0),
            quad: Quad::from_rect(Rect::new(0.0, 20.0, 50.0, 40.0)),
            frame: Affine::IDENTITY,
            reading_order: 1,
            z_order: 0,
            children: vec![],
            text: None,
            graphics: None,
            image: None,
            source: SourceRef::default(),
            confidence: 0.9,
            raw_label: Some("table cell".into()),
            attrs: None,
        };
        paragraph.children = vec![2];
        VisualDoc {
            fonts: vec![FontFace {
                name: "Test".into(),
                weight: 400,
                ..FontFace::default()
            }],
            pages: vec![VisualPage {
                index: 0,
                box_page: Rect::new(0.0, 0.0, 200.0, 300.0),
                regions: vec![paragraph, cell],
                reading_order: vec![1, 2],
            }],
        }
    }

    #[test]
    fn affine_then_maps_in_order() {
        let frame = Affine::scale(2.0, 2.0).then(Affine::translate(10.0, 20.0));
        assert_eq!(frame.map(Point::new(1.0, 0.0)), Point::new(12.0, 20.0));
        assert_eq!(frame.map(Point::new(0.0, 1.0)), Point::new(10.0, 22.0));
    }

    #[test]
    fn region_tree_keeps_parent_and_reading_order() {
        let doc = sample_visual();
        let page = &doc.pages[0];
        assert_eq!(page.reading_order, vec![1, 2]);
        assert_eq!(page.regions[0].children, vec![2]);
        assert_eq!(page.regions[1].parent, Some(1));
        assert_eq!(page.regions[1].kind, RegionKind::TableCell);
    }

    #[test]
    fn visual_doc_round_trips_through_json() {
        let doc = sample_visual();
        let json = serde_json::to_string(&doc).expect("serialize");
        let back: VisualDoc = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(doc, back);
    }

    #[test]
    fn paint_copies_default_is_one_and_records_offsets() {
        let mut paint = PaintCopies::default();
        assert_eq!(paint.copies, 1);
        paint.copies = 2;
        paint.offsets.push(Point::new(0.2, 0.0));
        assert_eq!(paint.offsets.len(), 1);
    }

    #[test]
    fn tagged_text_keeps_spans_and_placeholders() {
        let mut unit = TransUnit {
            id: 7,
            page: 0,
            regions: vec![1],
            node: None,
            kind: UnitKind::Paragraph,
            size: 10.0,
            source: TaggedText {
                plain: "Prior work [1] agrees".into(),
                spans: vec![StyleSpan {
                    start: 0,
                    end: 5,
                    style: CharStyle::default(),
                    font: 0,
                    size: 10.0,
                    tag: 1,
                }],
                placeholders: vec![Placeholder {
                    id: 1,
                    kind: PlaceholderKind::Citation,
                    text: "[1]".into(),
                    offset: 11,
                    source: SourceRef::default(),
                }],
            },
            target: None,
            style: CharStyle::default(),
            constraints: LayoutBox::default(),
            status: UnitStatus::Pending,
            continuation: None,
            policy: Policy::default(),
            provenance: Vec::new(),
            word_slots: Vec::new(),
            cell: None,
            line_anchored: false,
            vertical: false,
            breadcrumbs: Vec::new(),
            token_estimate: None,
        };
        assert_eq!(unit.source.spans[0].tag, 1);
        assert_eq!(unit.source.placeholders[0].text, "[1]");
        unit.status = UnitStatus::Translated;
        assert_eq!(unit.status, UnitStatus::Translated);
    }
}
