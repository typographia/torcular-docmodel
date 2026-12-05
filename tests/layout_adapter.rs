#![cfg(feature = "layout-adapter")]

use torcular_docmodel::{visual_page, RegionKind};
use torcular_layout::{
    text_flags_for_char, GlyphCompact, GlyphFlags, GlyphStyle, GlyphText, LayoutPage, PageBox,
    TextDirection, MICRO_POINTS_PER_POINT as M, NO_MCID,
};

fn push_glyph(page: &mut LayoutPage, text: char, x: i64, y: i64, size: i64, object: u32) {
    let trm = [size * M, 0, 0, size * M];
    let style = page.intern_style(GlyphStyle {
        trm,
        font_size: size * M,
        font: 0,
        text_object: object,
        show_object: object,
        mcid: NO_MCID,
        marked: 0,
        tfs: size as i32,
        rise: 0,
        italic_angle_mdeg: 0,
        vertical: false,
        fill_rgb: [0, 0, 0],
        band_top: size * M,
        band_bottom: -2 * M,
        ink: [0, 0, 0, 0],
        metric_bits: GlyphStyle::compute_metrics(trm, false),
    });
    page.glyphs.push(GlyphCompact {
        text: GlyphText::char(text),
        char_code: text as u32,
        origin: [x * M, y * M],
        advance: [5 * M, 0],
        pen_delta: [0, 0],
        shift: [0, 0],
        style,
        dir: TextDirection::Ltr,
        flags: GlyphFlags::default(),
        text_flags: text_flags_for_char(text),
    });
    page.bboxes.push(torcular_layout::Rect::new(
        x * M,
        (y - 2) * M,
        (x + 5) * M,
        (y + size) * M,
    ));
}

#[test]
fn adapter_projects_text_regions_and_merges_redraw_copies() {
    let mut page = LayoutPage::new(1, PageBox::default());
    page.fonts.push("Test".into());
    push_glyph(&mut page, 'A', 10, 100, 12, 1);
    // A redraw of the same character at the same origin and advance.
    push_glyph(&mut page, 'A', 10, 100, 12, 2);
    push_glyph(&mut page, 'B', 20, 100, 12, 3);
    page.group();

    let visual = visual_page(&page);
    assert_eq!(visual.index, 1);
    assert!(!visual.regions.is_empty());
    let region = visual
        .regions
        .iter()
        .find(|region| region.text.is_some())
        .expect("a text region");
    assert_eq!(region.kind, RegionKind::Text);
    assert_eq!(region.source.provider, "torcular-layout");
    assert!(region.bbox.width() > 0.0 && region.bbox.height() > 0.0);

    let content = region.text.as_ref().expect("text content");
    let chars: Vec<_> = content
        .lines
        .iter()
        .flat_map(|line| line.chars.iter())
        .collect();
    assert_eq!(chars.len(), 2, "the redrawn A is one char with copies");
    let a = chars.iter().find(|ch| ch.unicode == Some('A')).expect("A");
    assert_eq!(a.paint.copies, 2);
    assert_eq!(a.paint.offsets.len(), 1);
    assert_eq!(a.origin, torcular_docmodel::Point::new(10.0, 100.0));
    assert!(!content.spans.is_empty());
    assert!(content.spans[0].size > 0.0);
}

#[test]
fn adapter_page_round_trips_through_json() {
    let mut page = LayoutPage::new(1, PageBox::default());
    page.fonts.push("Test".into());
    push_glyph(&mut page, 'A', 10, 100, 12, 1);
    page.group();
    let visual = visual_page(&page);
    let json = serde_json::to_string(&visual).expect("serialize");
    let back: torcular_docmodel::VisualPage = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(visual, back);
}
