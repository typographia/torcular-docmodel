#![cfg(feature = "translation-doc-ir")]

use torcular_docmodel::doc_ir::{
    DocIr, Paragraph, ParagraphStatus, Placeholder as LegacyPlaceholder, PlaceholderKind,
    PlaceholderRender, Seg, SegStyle, SegText, SemClass, SemPage,
};
use torcular_docmodel::{PolicyAction, TransDoc, UnitKind, UnitStatus};
use torcular_layout::{Rect, MICRO_POINTS_PER_POINT as M};

fn paragraph(id: u32, class: SemClass, text: SegText, translation: Option<SegText>) -> Paragraph {
    Paragraph {
        id,
        src_page: 1,
        blocks: Vec::new(),
        region: Rect::new(0, 0, 100 * M, 50 * M),
        size_pt: 12.0,
        style_id: 0,
        class,
        text,
        translation,
        fit: None,
        status: ParagraphStatus::Translated,
        line_anchored: false,
        has_vertical_line: false,
        cell: false,
    }
}

#[test]
fn legacy_paragraphs_projects_to_transdoc_units() {
    let text = SegText {
        segments: vec![
            Seg::Text("Hello".into()),
            Seg::Placeholder(LegacyPlaceholder {
                id: 3,
                kind: PlaceholderKind::Formula,
                source: 0..0,
                text: "x".into(),
                render: PlaceholderRender::Keep,
            }),
        ],
    };
    let ir = DocIr {
        pages: vec![SemPage {
            index: 1,
            size: [612 * M, 792 * M],
            paragraphs: vec![
                paragraph(7, SemClass::Body, text, Some(SegText::plain("Bonjour"))),
                paragraph(
                    8,
                    SemClass::Header,
                    SegText::plain("Page header"),
                    None,
                ),
            ],
        }],
        styles: vec![SegStyle {
            font: "F".into(),
            size_pt: 12.0,
        }],
    };

    let trans = TransDoc::from_doc_ir(&ir);
    assert_eq!(trans.units.len(), 2);
    let unit = &trans.units[0];
    assert_eq!(unit.id, 7);
    assert_eq!(unit.kind, UnitKind::Paragraph);
    assert_eq!(unit.source.plain, "Hello");
    assert_eq!(unit.source.placeholders.len(), 1);
    assert_eq!(unit.source.placeholders[0].offset, 5);
    assert_eq!(unit.target.as_ref().expect("target").plain, "Bonjour");
    assert_eq!(unit.size, 12.0);
    assert_eq!(unit.constraints.rect.width(), 100.0);
    assert_eq!(unit.status, UnitStatus::Translated);

    let header = &trans.units[1];
    assert_eq!(header.kind, UnitKind::Header);
    assert_eq!(header.policy.action, PolicyAction::Skip);
    assert_eq!(header.status, UnitStatus::Translated);
}

#[test]
fn layout_page_can_be_built_and_exposed_as_units() {
    use torcular_layout::{
        Glyph, GlyphFlags, GlyphText, LayoutPage, PageBox, Point, Rect as LayoutRect, TextDirection,
        NO_MCID,
    };
    fn glyph(text: char) -> Glyph {
        Glyph {
            fill_rgb: [0, 0, 0],
            text: GlyphText::char(text),
            text_object: 0,
            mcid: NO_MCID,
            marked: 0,
            font: 0,
            font_size: 12 * M,
            origin: Point::new(10 * M, 100 * M),
            advance: Point::new(12 * M, 0),
            tfs: 12 * M,
            pen: Point::new(10 * M, 100 * M),
            shift: Point::ZERO,
            trm: [12 * M, 0, 0, 12 * M],
            bbox_tight: LayoutRect::new(10 * M, 88 * M, 22 * M, 112 * M),
            dir: TextDirection::Ltr,
            vertical: false,
            rise: 0,
            flags: GlyphFlags::default(),
        }
    }
    let mut page = LayoutPage::new(1, PageBox::default());
    page.fonts.push("F".into());
    page.set_glyphs(vec![glyph('A')]);
    page.group();
    let trans = TransDoc::from_layout_pages([&page], &[792.0]);
    assert!(!trans.units.is_empty());
    assert!(trans
        .units
        .iter()
        .any(|unit| unit.source.plain.contains('A')));
}

fn source_run(text: &str, x: f64, advance: f64) -> torcular_docmodel::doc_ir::SourceRun {
    torcular_docmodel::doc_ir::SourceRun {
        text: text.to_string(),
        x_pt: x,
        advance_pt: advance,
        size_pt: 10.0,
        baseline_pt: 0.0,
        font: "Helvetica".into(),
        glyphs: Vec::new(),
        fill_rgb: [0, 0, 0],
        italic_angle_deg: 0.0,
    }
}

fn source_line(
    text: &str,
    baseline: f64,
    runs: Vec<torcular_docmodel::doc_ir::SourceRun>,
) -> torcular_docmodel::doc_ir::SourceLine {
    torcular_docmodel::doc_ir::SourceLine {
        text: text.to_string(),
        x_pt: 4.0,
        baseline_pt: baseline,
        width_pt: 92.0,
        segments: Vec::new(),
        fill_rgb: [0, 0, 0],
        runs_typography: runs,
        font: "Helvetica".into(),
        span_text: String::new(),
        style_spans: Vec::new(),
        words: Vec::new(),
        orientation_deg: 0,
        italic_angle_deg: 0.0,
        size_pt: 10.0,
    }
}

#[test]
fn split_cell_units_authors_cell_and_residual_units() {
    use torcular_docmodel::doc_ir::{GridCell, TableGrid};

    let lines = vec![
        source_line(
            "Header A",
            30.0,
            vec![source_run("Header", 4.0, 20.0), source_run("A", 60.0, 5.0)],
        ),
        source_line(
            "First second",
            10.0,
            vec![source_run("First", 4.0, 20.0), source_run("second", 60.0, 25.0)],
        ),
    ];
    let grid = TableGrid {
        region: Rect::new(0, 0, 100 * M, 40 * M),
        cells: vec![
            GridCell {
                left: 0,
                bottom: 0,
                right: 50 * M,
                top: 40 * M,
                row: 0,
                column: 0,
                ..GridCell::default()
            },
            GridCell {
                left: 50 * M,
                bottom: 20 * M,
                right: 100 * M,
                top: 40 * M,
                row: 0,
                column: 1,
                ..GridCell::default()
            },
            GridCell {
                left: 50 * M,
                bottom: 0,
                right: 100 * M,
                top: 20 * M,
                row: 1,
                column: 1,
                ..GridCell::default()
            },
        ],
    };
    let ir = DocIr {
        pages: vec![SemPage {
            index: 1,
            size: [612 * M, 792 * M],
            paragraphs: vec![paragraph(
                7,
                SemClass::Body,
                SegText::plain("Header A First second"),
                None,
            )],
        }],
        styles: Vec::new(),
    };
    let split = TransDoc::split_cell_units(&ir, &[vec![lines]], &[vec![grid]]);

    assert_eq!(split.doc.grids.len(), 1, "the page grid travels on the TransDoc");
    assert_eq!(split.paragraphs[0].len(), 2, "cell + residual");
    assert_eq!(split.lines[0].len(), 2, "one line set per split paragraph");
    assert_eq!(split.doc.units.len(), 2, "one unit per split paragraph");

    let cell = &split.doc.units[0];
    assert_eq!(cell.id, 8, "the cell takes a fresh page-wide id");
    assert_eq!(cell.kind, UnitKind::TableCell);
    assert_eq!(cell.source.plain, "Header First");
    let slot = cell.cell.expect("cell unit carries its grid slot");
    assert_eq!((slot.grid, slot.row, slot.column), (0, 0, 0));

    let residual = &split.doc.units[1];
    assert_eq!(residual.id, 9);
    assert_eq!(residual.source.plain, "A second");
    assert!(residual.cell.is_none(), "residual runs are not a cell");
}

#[test]
fn split_cell_units_without_grids_keeps_plain_units() {
    let ir = DocIr {
        pages: vec![SemPage {
            index: 1,
            size: [612 * M, 792 * M],
            paragraphs: vec![paragraph(3, SemClass::Body, SegText::plain("Body"), None)],
        }],
        styles: Vec::new(),
    };
    let split = TransDoc::split_cell_units(&ir, &[vec![Vec::new()]], &[Vec::new()]);
    assert!(split.doc.units[0].cell.is_none());
    assert!(split.doc.grids.is_empty());
    assert_eq!(split.paragraphs[0].len(), 1);
}


