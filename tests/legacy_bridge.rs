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
