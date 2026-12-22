use torcular_docmodel::semantic::{CharRange, Inline, InlineKind, SemanticDoc};
use torcular_docmodel::{
    Affine, Char, CharStyle, PaintCopies, Point, Quad, Rect, Region, RegionKind, SourceRef,
    TextContent, TextLine, TransDoc, UnitKind, VisualDoc, VisualPage,
};

fn glyph(ch: char, x: f64) -> Char {
    Char {
        unicode: Some(ch),
        code: ch as u32,
        font: 0,
        size: 10.0,
        origin: Point::new(x, 0.0),
        advance: Point::new(5.0, 0.0),
        quad: Quad::from_rect(Rect::new(x, -2.0, x + 5.0, 10.0)),
        trf: Affine::IDENTITY,
        style: CharStyle::default(),
        paint: PaintCopies::default(),
        bidi_level: 0,
    }
}

fn region(id: u32, kind: RegionKind, text: Option<TextContent>) -> Region {
    Region {
        id,
        parent: None,
        kind,
        bbox: Rect::new(0.0, 0.0, 100.0, 20.0),
        quad: Quad::from_rect(Rect::new(0.0, 0.0, 100.0, 20.0)),
        frame: Affine::IDENTITY,
        reading_order: id - 1,
        z_order: 0,
        children: Vec::new(),
        text,
        graphics: None,
        image: None,
        source: SourceRef {
            provider: "test".to_string(),
            page: 1,
            ..SourceRef::default()
        },
        confidence: 1.0,
        raw_label: None,
        attrs: None,
    }
}

fn text_content(chars: Vec<Char>) -> TextContent {
    TextContent {
        lines: vec![TextLine {
            bbox: Rect::new(0.0, 0.0, 100.0, 20.0),
            origin: Point::new(0.0, 0.0),
            dir: Point::new(1.0, 0.0),
            chars,
            justify: torcular_docmodel::Justify::Left,
        }],
        ..TextContent::default()
    }
}

fn visual() -> VisualDoc {
    let paragraph = region(
        1,
        RegionKind::Paragraph,
        Some(text_content(vec![
            glyph('A', 0.0),
            glyph(' ', 5.0),
            glyph('B', 10.0),
        ])),
    );
    let heading = region(
        2,
        RegionKind::Heading,
        Some(text_content(vec![glyph('H', 0.0)])),
    );
    let header = region(
        3,
        RegionKind::Header,
        Some(text_content(vec![glyph('R', 0.0)])),
    );
    let cell = region(
        4,
        RegionKind::TableCell,
        Some(text_content(vec![glyph('C', 0.0)])),
    );
    VisualDoc {
        fonts: Vec::new(),
        pages: vec![VisualPage {
            index: 1,
            box_page: Rect::new(0.0, 0.0, 612.0, 792.0),
            regions: vec![paragraph, heading, header, cell],
            reading_order: vec![1, 2, 3, 4],
        }],
    }
}

#[test]
fn semantic_blocks_become_units_with_kind_policy_and_node_id() {
    let visual = visual();
    let semantic = SemanticDoc::from_visual(&visual);
    let trans = TransDoc::from_semantic(&semantic, &visual);

    assert_eq!(trans.units.len(), 4);
    let kinds: Vec<UnitKind> = trans.units.iter().map(|unit| unit.kind).collect();
    assert_eq!(
        kinds,
        vec![
            UnitKind::Paragraph,
            UnitKind::Heading,
            UnitKind::Header,
            UnitKind::TableCell
        ]
    );
    assert_eq!(trans.units[0].source.plain, "A B");
    assert_eq!(trans.units[1].source.plain, "H");
    assert_eq!(trans.units[0].constraints.rect.width(), 100.0);
    assert_eq!(trans.units[0].page, 1);
    assert_eq!(trans.units[0].regions, vec![1]);
    assert_eq!(trans.units[0].node, Some(semantic.blocks[0].id));
    assert_eq!(
        trans.units[2].policy.action,
        torcular_docmodel::PolicyAction::Skip
    );
    assert_eq!(
        trans.units[2].status,
        torcular_docmodel::UnitStatus::Skipped
    );
    assert_eq!(
        trans.units[0].policy.action,
        torcular_docmodel::PolicyAction::Translate
    );
}

#[test]
fn math_inlines_become_formula_placeholders() {
    let visual = visual();
    let mut semantic = SemanticDoc::from_visual(&visual);
    let math_id = 99;
    semantic.blocks[0].inlines.push(Inline {
        id: math_id,
        kind: InlineKind::Math,
        text: Some("x^2".to_string()),
        region: Some(1),
        chars: Some(CharRange::new(3, 3)),
        ..Inline::default()
    });
    semantic.spans.insert(
        math_id,
        SourceRef {
            provider: "test".to_string(),
            page: 1,
            ..SourceRef::default()
        },
        CharRange::new(3, 3),
    );

    let trans = TransDoc::from_semantic(&semantic, &visual);
    let unit = &trans.units[0];
    assert_eq!(unit.source.plain, "A B");
    assert_eq!(unit.source.placeholders.len(), 1);
    assert_eq!(
        unit.source.placeholders[0].kind,
        torcular_docmodel::PlaceholderKind::Formula
    );
    assert_eq!(unit.source.placeholders[0].text, "x^2");
    assert_eq!(unit.source.placeholders[0].offset, 3);
}
