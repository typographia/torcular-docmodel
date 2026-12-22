#![cfg(feature = "display-adapter")]

use torcular_display::{BlendMode, DisplayList, DrawOp};
use torcular_docmodel::{visual_page_with_display, RegionKind};
use torcular_layout::{LayoutPage, PageBox, Rect as LayoutRect, MICRO_POINTS_PER_POINT as M};

fn path(x: i64, y: i64, w: i64, h: i64) -> DrawOp {
    DrawOp::Path {
        segments: Vec::new(),
        bbox: LayoutRect::new(x, y, x + w, y + h),
        fill: Some([0.0, 0.0, 0.0, 1.0]),
        stroke: None,
        width: 0.0,
        stroke_style: None,
        even_odd: false,
        glyph: None,
        rect_aa: false,
        blend: BlendMode::Normal,
    }
}

#[test]
fn display_ops_become_regions_and_groups_recurse() {
    let page = LayoutPage::new(1, PageBox::default());
    let mut display = DisplayList::default();
    display.push(path(10 * M, 10 * M, 10 * M, 10 * M));
    display.push(DrawOp::Group {
        alpha: 1.0,
        blend: BlendMode::Normal,
        isolated: false,
        knockout: false,
        gray: false,
        ops: vec![path(30 * M, 30 * M, 20 * M, 10 * M)],
    });

    let visual = visual_page_with_display(&page, &display);
    assert_eq!(visual.regions.len(), 2);
    assert!(visual
        .regions
        .iter()
        .all(|region| region.kind == RegionKind::Drawing));
    assert!(visual
        .regions
        .iter()
        .all(|region| region.source.provider == "torcular-display"));
    assert_eq!(visual.regions[0].bbox.width(), 10.0);
    assert_eq!(visual.reading_order.len(), 2);
    assert!(visual.regions[1].bbox.left > visual.regions[0].bbox.left);
}
