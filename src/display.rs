//! Project the display list's non-text operations into VisualDoc regions.
//!
//! The layout adapter already records text; this adapter adds the drawing,
//! image, shading and tiling facts that a translation overlay must preserve.
//! The DisplayList uses layout micro-points, so the conversion is exact.

use crate::geometry::{Affine, Quad, Rect};
use crate::layout::visual_page;
use crate::visual::{
    GraphicsKind, GraphicsRef, ImageRef, Region, RegionKind, SourceRef, VisualPage,
};
use torcular_display::{DisplayList, DrawOp};
use torcular_layout::{LayoutPage, MICRO_POINTS_PER_POINT};

const MICRO: f64 = MICRO_POINTS_PER_POINT as f64;

fn pt(value: i64) -> f64 {
    value as f64 / MICRO
}

fn rect(value: torcular_layout::Rect) -> Rect {
    Rect::new(
        pt(value.left),
        pt(value.bottom),
        pt(value.right),
        pt(value.top),
    )
}

fn source(page: u32) -> SourceRef {
    SourceRef {
        provider: "torcular-display".to_string(),
        page,
        ..SourceRef::default()
    }
}

/// Build a VisualPage with both the layout text regions and the display
/// list's non-text regions.  GlyphRun/Glyph ops are skipped: the layout
/// adapter already records them with source refs and decoded text.
#[must_use]
pub fn visual_page_with_display(page: &LayoutPage, display: &DisplayList) -> VisualPage {
    let mut visual = visual_page(page);
    let mut next_id = visual
        .regions
        .iter()
        .map(|region| region.id)
        .max()
        .unwrap_or(0)
        + 1;
    let mut next_order = visual
        .regions
        .iter()
        .map(|region| region.reading_order)
        .max()
        .unwrap_or(0)
        + 1;
    let mut added = Vec::new();
    collect_ops(
        &display.ops,
        page.page,
        &mut next_id,
        &mut next_order,
        &mut added,
    );
    for region in added {
        visual.reading_order.push(region.id);
        visual.regions.push(region);
    }
    visual
}

fn collect_ops(
    ops: &[DrawOp],
    page: u32,
    next_id: &mut u32,
    next_order: &mut u32,
    out: &mut Vec<Region>,
) {
    for op in ops {
        match op {
            DrawOp::Path { bbox, .. } | DrawOp::GlyphPath { bbox, .. } => {
                let bbox = rect(*bbox);
                if bbox.width() > 0.0 && bbox.height() > 0.0 {
                    let kind = if bbox.height() <= 1.0 || bbox.width() <= 1.0 {
                        RegionKind::Separator
                    } else {
                        RegionKind::Drawing
                    };
                    out.push(make_region(
                        next_id,
                        next_order,
                        kind,
                        bbox,
                        page,
                        Some(GraphicsKind::Drawing),
                        false,
                    ));
                }
            }
            DrawOp::Image { bbox, .. } | DrawOp::StencilMask { bbox, .. } => {
                let bbox = rect(*bbox);
                if bbox.width() > 0.0 && bbox.height() > 0.0 {
                    out.push(make_region(
                        next_id,
                        next_order,
                        RegionKind::Image,
                        bbox,
                        page,
                        None,
                        true,
                    ));
                }
            }
            DrawOp::Shading { bbox, .. } | DrawOp::TilingPattern { bbox, .. } => {
                let bbox = rect(*bbox);
                if bbox.width() > 0.0 && bbox.height() > 0.0 {
                    out.push(make_region(
                        next_id,
                        next_order,
                        RegionKind::Background,
                        bbox,
                        page,
                        Some(GraphicsKind::Background),
                        false,
                    ));
                }
            }
            DrawOp::Group { ops, .. } | DrawOp::Clip { ops, .. } | DrawOp::SoftMask { ops, .. } => {
                collect_ops(ops, page, next_id, next_order, out);
            }
            DrawOp::CmykGroup { cmy, k, .. } => {
                collect_ops(cmy, page, next_id, next_order, out);
                collect_ops(k, page, next_id, next_order, out);
            }
            DrawOp::GlyphRun { .. } | DrawOp::Glyph { .. } => {}
        }
    }
}

fn make_region(
    next_id: &mut u32,
    next_order: &mut u32,
    kind: RegionKind,
    bbox: Rect,
    page: u32,
    graphics: Option<GraphicsKind>,
    image: bool,
) -> Region {
    let id = *next_id;
    *next_id = next_id.saturating_add(1);
    let reading_order = *next_order;
    *next_order = next_order.saturating_add(1);
    let source = source(page);
    Region {
        id,
        parent: None,
        kind,
        bbox,
        quad: Quad::from_rect(bbox),
        frame: Affine::IDENTITY,
        reading_order,
        z_order: reading_order,
        children: Vec::new(),
        text: None,
        graphics: graphics.map(|kind| GraphicsRef {
            kind,
            source: source.clone(),
        }),
        image: image.then(|| ImageRef {
            asset: 0,
            source: source.clone(),
        }),
        source,
        confidence: 1.0,
        raw_label: Some(
            if image {
                "display:image"
            } else {
                "display:path"
            }
            .to_string(),
        ),
        attrs: None,
    }
}
