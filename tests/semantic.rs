use torcular_docmodel::semantic::{InlineKind, MetaValue, SemanticDoc};
use torcular_docmodel::{
    Affine, BlockKind, Char, CharStyle, PaintCopies, Point, Quad, Rect, Region, RegionKind,
    SourceRef, TextContent, TextLine, VisualDoc, VisualPage,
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

#[test]
fn semantic_projection_keeps_region_and_character_ranges() {
    let paragraph = region(
        7,
        RegionKind::Paragraph,
        Some(text_content(vec![
            glyph('A', 0.0),
            glyph(' ', 5.0),
            glyph('B', 10.0),
        ])),
    );
    let heading = region(8, RegionKind::Heading, Some(text_content(vec![glyph('H', 0.0)])));
    let drawing = region(9, RegionKind::Drawing, None);
    let visual = VisualDoc {
        fonts: Vec::new(),
        pages: vec![VisualPage {
            index: 1,
            box_page: Rect::new(0.0, 0.0, 612.0, 792.0),
            regions: vec![paragraph, heading, drawing],
            reading_order: vec![7, 8, 9],
        }],
    };

    let semantic = SemanticDoc::from_visual(&visual);
    assert_eq!(semantic.meta.get("pages"), Some(&MetaValue::String("1".into())));
    assert_eq!(semantic.blocks.len(), 3);

    let para = &semantic.blocks[0];
    assert_eq!(para.kind, BlockKind::Para);
    assert_eq!(para.region, Some(7));
    assert!(para.attrs.has_class("paragraph"));
    let kinds: Vec<InlineKind> = para.inlines.iter().map(|inline| inline.kind).collect();
    assert_eq!(kinds, vec![InlineKind::Str, InlineKind::Space, InlineKind::Str]);
    let texts: Vec<Option<&str>> = para.inlines.iter().map(|inline| inline.text.as_deref()).collect();
    assert_eq!(texts, vec![Some("A"), None, Some("B")]);
    assert_eq!(semantic.spans.get(para.id).expect("block span").chars.end, 3);
    for inline in &para.inlines {
        assert!(semantic.spans.get(inline.id).is_some(), "inline span");
    }

    let head = &semantic.blocks[1];
    assert_eq!(head.kind, BlockKind::Header);
    assert_eq!(head.level, Some(1));

    let opaque = &semantic.blocks[2];
    assert_eq!(opaque.kind, BlockKind::Opaque);
    assert!(semantic.spans.get(opaque.id).is_some());

    let json = serde_json::to_string(&semantic).expect("serialize");
    let back: SemanticDoc = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(back, semantic);
}
