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

fn text(ch: char) -> Option<TextContent> {
    Some(text_content(vec![glyph(ch, 0.0)]))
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
    let heading = region(
        8,
        RegionKind::Heading,
        Some(text_content(vec![glyph('H', 0.0)])),
    );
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
    assert_eq!(
        semantic.meta.get("pages"),
        Some(&MetaValue::String("1".into()))
    );
    assert_eq!(semantic.blocks.len(), 3);

    let para = &semantic.blocks[0];
    assert_eq!(para.kind, BlockKind::Para);
    assert_eq!(para.region, Some(7));
    assert!(para.attrs.has_class("paragraph"));
    let kinds: Vec<InlineKind> = para.inlines.iter().map(|inline| inline.kind).collect();
    assert_eq!(
        kinds,
        vec![InlineKind::Str, InlineKind::Space, InlineKind::Str]
    );
    let texts: Vec<Option<&str>> = para
        .inlines
        .iter()
        .map(|inline| inline.text.as_deref())
        .collect();
    assert_eq!(texts, vec![Some("A"), None, Some("B")]);
    assert_eq!(
        semantic.spans.get(para.id).expect("block span").chars.end,
        3
    );
    for inline in &para.inlines {
        assert!(semantic.spans.get(inline.id).is_some(), "inline span");
    }

    let head = &semantic.blocks[1];
    assert_eq!(head.kind, BlockKind::Header);
    assert_eq!(head.level, Some(1));

    let opaque = &semantic.blocks[2];
    assert_eq!(opaque.kind, BlockKind::Opaque);
    assert!(semantic.spans.get(opaque.id).is_some());

    let projections = semantic.projections();
    let para_row = projections
        .iter()
        .find(|row| row.node == para.id)
        .expect("block projection");
    assert_eq!(para_row.pandoc_kind, "para");
    assert_eq!(para_row.semantic_kind, "para");
    assert_eq!(para_row.visual_region, Some(7));
    assert!(para_row.source.is_some());
    assert!(para_row.extras.iter().any(|extra| extra == "region"));
    let inline_row = projections
        .iter()
        .find(|row| row.node == para.inlines[0].id)
        .expect("inline projection");
    assert_eq!(inline_row.pandoc_kind, "str");
    assert!(inline_row.extras.iter().any(|extra| extra == "chars"));

    let json = serde_json::to_string(&semantic).expect("serialize");
    let back: SemanticDoc = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(back, semantic);
}

#[test]
fn table_and_figure_children_become_structured_blocks() {
    let mut table = region(10, RegionKind::Table, None);
    let mut caption = region(11, RegionKind::Caption, text('T'));
    caption.parent = Some(10);
    let mut row1 = region(13, RegionKind::TableRow, None);
    row1.parent = Some(10);
    row1.children = vec![15, 16];
    let mut row2 = region(14, RegionKind::TableRow, None);
    row2.parent = Some(10);
    row2.children = vec![17, 18];
    let mut cell15 = region(15, RegionKind::TableCell, text('A'));
    cell15.parent = Some(13);
    let mut cell16 = region(16, RegionKind::TableCell, text('B'));
    cell16.parent = Some(13);
    let mut cell17 = region(17, RegionKind::TableCell, text('C'));
    cell17.parent = Some(14);
    let mut cell18 = region(18, RegionKind::TableCell, text('D'));
    cell18.parent = Some(14);
    table.children = vec![11, 13, 14];

    let mut figure = region(20, RegionKind::Figure, None);
    let mut fig_caption = region(21, RegionKind::Caption, text('F'));
    fig_caption.parent = Some(20);
    let mut fig_body = region(22, RegionKind::Paragraph, text('G'));
    fig_body.parent = Some(20);
    figure.children = vec![21, 22];

    let visual = VisualDoc {
        fonts: Vec::new(),
        pages: vec![VisualPage {
            index: 1,
            box_page: Rect::new(0.0, 0.0, 612.0, 792.0),
            regions: vec![
                table,
                caption,
                row1,
                row2,
                cell15,
                cell16,
                cell17,
                cell18,
                figure,
                fig_caption,
                fig_body,
            ],
            reading_order: vec![10, 20],
        }],
    };

    let semantic = SemanticDoc::from_visual(&visual);
    assert_eq!(semantic.blocks.len(), 2);

    let table_block = &semantic.blocks[0];
    assert_eq!(table_block.kind, BlockKind::Table);
    let table = table_block.table.as_ref().expect("table");
    assert_eq!(table.columns.len(), 2);
    assert_eq!(table.body.len(), 4);
    assert_eq!(table.body[0].row, 0);
    assert_eq!(table.body[0].column, 0);
    assert_eq!(table.body[3].row, 1);
    assert_eq!(table.body[3].column, 1);
    assert!(table.caption.is_some());
    assert_eq!(
        table.body[0].blocks[0].inlines[0].text.as_deref(),
        Some("A")
    );
    // Cell regions are not duplicated at top level.
    assert!(!semantic.blocks.iter().any(|block| block.region == Some(15)));

    let figure_block = &semantic.blocks[1];
    assert_eq!(figure_block.kind, BlockKind::Figure);
    let figure = figure_block.figure.as_ref().expect("figure");
    assert_eq!(figure.blocks.len(), 1);
    assert!(figure.caption.is_some());
    assert_eq!(figure.blocks[0].region, Some(22));

    let mut ids = Vec::new();
    semantic.walk(&mut |node| ids.push(node.id()));
    let mut unique = ids.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(ids.len(), unique.len(), "walk visits every node once");
    assert!(ids.len() >= 10);

    let mut block_count = 0;
    semantic.walk_blocks(&mut |_| block_count += 1);
    assert!(block_count >= 6);

    let mut inline_count = 0;
    semantic.walk_inlines(&mut |_| inline_count += 1);
    assert!(inline_count >= 6);
}

#[test]
fn table_head_and_foot_follow_row_labels() {
    let mut table = region(30, RegionKind::Table, None);
    let mut head_row = region(31, RegionKind::TableRow, None);
    head_row.parent = Some(30);
    head_row.raw_label = Some("head".to_string());
    head_row.children = vec![33];
    let mut foot_row = region(32, RegionKind::TableRow, None);
    foot_row.parent = Some(30);
    foot_row.raw_label = Some("foot".to_string());
    foot_row.children = vec![34];
    let mut head_cell = region(33, RegionKind::TableCell, text('H'));
    head_cell.parent = Some(31);
    let mut foot_cell = region(34, RegionKind::TableCell, text('F'));
    foot_cell.parent = Some(32);
    table.children = vec![31, 32];

    let visual = VisualDoc {
        fonts: Vec::new(),
        pages: vec![VisualPage {
            index: 1,
            box_page: Rect::new(0.0, 0.0, 612.0, 792.0),
            regions: vec![table, head_row, foot_row, head_cell, foot_cell],
            reading_order: vec![30],
        }],
    };
    let semantic = SemanticDoc::from_visual(&visual);
    let table = semantic.blocks[0].table.as_ref().expect("table");
    assert_eq!(table.head.len(), 1);
    assert_eq!(table.foot.len(), 1);
    assert!(table.body.is_empty());
}

#[test]
fn table_attrs_carry_short_caption_and_cell_spans() {
    let mut table = region(40, RegionKind::Table, None);
    let mut caption = region(41, RegionKind::Caption, text('L'));
    caption.parent = Some(40);
    caption.attrs = Some(torcular_docmodel::Attrs::new("cap", Vec::new()));
    if let Some(attrs) = caption.attrs.as_mut() {
        attrs.insert("short_caption", "S");
    }
    let mut head_row = region(42, RegionKind::TableRow, None);
    head_row.parent = Some(40);
    head_row.raw_label = Some("head".to_string());
    head_row.children = vec![43, 44];
    let mut wide = region(43, RegionKind::TableCell, text('W'));
    wide.parent = Some(42);
    wide.attrs = Some(torcular_docmodel::Attrs::new("wide", Vec::new()));
    if let Some(attrs) = wide.attrs.as_mut() {
        attrs.insert("colspan", "3");
    }
    let mut tall = region(44, RegionKind::TableCell, text('T'));
    tall.parent = Some(42);
    tall.attrs = Some(torcular_docmodel::Attrs::new("tall", Vec::new()));
    if let Some(attrs) = tall.attrs.as_mut() {
        attrs.insert("rowspan", "2");
    }
    table.children = vec![41, 42];

    let visual = VisualDoc {
        fonts: Vec::new(),
        pages: vec![VisualPage {
            index: 1,
            box_page: Rect::new(0.0, 0.0, 612.0, 792.0),
            regions: vec![table, caption, head_row, wide, tall],
            reading_order: vec![40],
        }],
    };
    let semantic = SemanticDoc::from_visual(&visual);
    let table = semantic.blocks[0].table.as_ref().expect("table");
    assert_eq!(table.head.len(), 2);
    assert!(table.body.is_empty());
    assert_eq!(table.head[0].col_span, 3);
    assert_eq!(table.head[1].row_span, 2);
    assert_eq!(table.columns.len(), 3);
    let short = table
        .caption
        .as_ref()
        .and_then(|caption| caption.short.as_ref())
        .expect("short");
    assert_eq!(short[0].text.as_deref(), Some("S"));
}
