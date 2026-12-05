use torcular_layout::{GlyphTable, LayoutPage, Rect as LayoutRect};

use crate::geometry::{Affine, Point, Pt, Quad, Rect};
use crate::visual::{
    Char, CharStyle, FontFace, FontId, Justify, PaintCopies, Region, RegionKind, SourceRef,
    StyleSpan, TextAlign, TextContent, TextLine, VisualDoc, VisualPage, WritingMode,
};

const MICRO: f64 = 1_000_000.0;

/// Recent glyph record for overlap dedup: code, char, font, origin, advance,
/// and the index of the kept char in the line.
type RecentGlyph = (u32, char, FontId, Point, (Pt, Pt), usize);

fn pt(value: i64) -> Pt {
    value as f64 / MICRO
}

fn point(value: torcular_layout::Point) -> Point {
    Point::new(pt(value.x), pt(value.y))
}

fn rect(value: LayoutRect) -> Rect {
    Rect::new(
        pt(value.left),
        pt(value.bottom),
        pt(value.right),
        pt(value.top),
    )
}

fn line_dir(orientation: i32) -> Point {
    let radians = f64::from(orientation).to_radians();
    Point::new(radians.cos(), radians.sin())
}

fn glyph_text(page: &LayoutPage, table: &GlyphTable<'_>, index: usize) -> String {
    let text = table.text(index);
    if let Some(ch) = text.as_char() {
        return ch.to_string();
    }
    text.as_id()
        .and_then(|id| page.texts.get(id as usize))
        .map_or_else(String::new, |text| text.as_ref().to_string())
}

fn face_traits(name: &str) -> (u16, bool) {
    let lower = name.to_ascii_lowercase();
    let weight = if lower.contains("bold")
        || lower.contains("black")
        || lower.contains("heavy")
        || lower.contains("semibold")
        || lower.contains("medi")
    {
        700
    } else {
        400
    };
    let italic = lower.contains("italic") || lower.contains("oblique");
    (weight, italic)
}

fn font_face(name: &str) -> FontFace {
    let (weight, italic) = face_traits(name);
    FontFace {
        name: name.to_string(),
        family: None,
        weight,
        italic,
        embedded: false,
    }
}

fn char_style(style: &torcular_layout::GlyphStyle, font_name: &str) -> CharStyle {
    let (weight, italic) = face_traits(font_name);
    let [r, g, b] = style.fill_rgb;
    CharStyle {
        weight,
        italic,
        colour: [r, g, b, 255],
        rise: pt(i64::from(style.rise)),
        letter_spacing: 0.0,
        underline: false,
        strikeout: false,
    }
}

/// Build one visual page from the reader's layout facts.
///
/// This is the reader-first adapter: it reads LayoutPage and does not change
/// or replace it.  Images/drawings are not projected yet; the region kinds and
/// source refs are ready for the DisplayList pass.
pub fn visual_page(page: &LayoutPage) -> VisualPage {
    let table = page.table();
    let mut regions = Vec::new();
    let mut reading_order = Vec::new();

    for (order, block) in page.blocks.iter().enumerate() {
        let id = order as u32 + 1;
        reading_order.push(id);
        let bbox = rect(block.bbox);
        let mut lines = Vec::new();
        let mut chars_all = Vec::new();
        let mut vertical = false;

        for line in &block.lines {
            let runs = page.line_runs(line);
            vertical |= runs.first().is_some_and(|run| run.vertical);
            let mut chars: Vec<Char> = Vec::new();
            let mut recent: Vec<RecentGlyph> = Vec::with_capacity(7);

            for run in runs {
                for index in run.glyphs() {
                    let text = glyph_text(page, &table, index);
                    if text.is_empty() {
                        continue;
                    }
                    let style = table.style(index);
                    let font_name = page
                        .fonts
                        .get(style.font as usize)
                        .map_or("unknown", |name| name.as_ref());
                    let style = char_style(style, font_name);
                    let origin = point(table.origin(index));
                    let advance = point(table.advance(index));
                    let trf = {
                        let matrix = table.style(index).trm;
                        Affine::new(
                            pt(matrix[0]),
                            pt(matrix[1]),
                            pt(matrix[2]),
                            pt(matrix[3]),
                            origin.x,
                            origin.y,
                        )
                    };
                    let quad = Quad::from_rect(rect(table.bbox_tight(index)));
                    let font = table.style(index).font;
                    let size = pt(table.style(index).font_size);
                    let code = table.char_code(index);
                    let pieces: Vec<char> = text.chars().collect();
                    let piece_count = pieces.len();

                    for (piece, ch) in pieces.into_iter().enumerate() {
                        let piece_advance = if piece + 1 == piece_count {
                            advance
                        } else {
                            Point::ZERO
                        };
                        // Overlap dedup: same code/face/advance/origin within
                        // 0.07 em is one redraw, recorded as paint copies.
                        let duplicate = if piece_count == 1
                            && (piece_advance.x != 0.0 || piece_advance.y != 0.0)
                        {
                            recent
                                .iter()
                                .find(
                                    |(
                                        recent_code,
                                        recent_ch,
                                        recent_font,
                                        recent_origin,
                                        recent_advance,
                                        _,
                                    )| {
                                        (if code != 0 && *recent_code != 0 {
                                            code == *recent_code
                                        } else {
                                            ch == *recent_ch
                                        }) && *recent_font == font
                                            && *recent_advance == (piece_advance.x, piece_advance.y)
                                            && (recent_origin.x - origin.x).abs() < 0.07 * size
                                            && (recent_origin.y - origin.y).abs() < 0.07 * size
                                    },
                                )
                                .map(|entry| entry.5)
                        } else {
                            None
                        };
                        if let Some(index) = duplicate {
                            let target = &mut chars[index];
                            target.paint.copies = target.paint.copies.saturating_add(1);
                            target.paint.offsets.push(Point::new(
                                origin.x - target.origin.x,
                                origin.y - target.origin.y,
                            ));
                            continue;
                        }
                        chars.push(Char {
                            unicode: Some(ch),
                            code,
                            font,
                            size,
                            origin,
                            advance: piece_advance,
                            quad,
                            trf,
                            style,
                            paint: PaintCopies::default(),
                            bidi_level: 0,
                        });
                        if piece_count == 1 {
                            recent.push((
                                code,
                                ch,
                                font,
                                origin,
                                (piece_advance.x, piece_advance.y),
                                chars.len() - 1,
                            ));
                            if recent.len() > 7 {
                                recent.remove(0);
                            }
                        }
                    }
                }
            }

            let line_bbox = rect(line.bbox);
            let origin = chars.first().map_or(Point::ZERO, |ch| ch.origin);
            chars_all.extend(chars.iter().cloned());
            lines.push(TextLine {
                bbox: line_bbox,
                origin,
                dir: line_dir(line.orientation),
                chars,
                justify: Justify::Unknown,
            });
        }

        let spans = style_spans(&chars_all);
        let text = if lines.is_empty() {
            None
        } else {
            Some(TextContent {
                style: chars_all
                    .first()
                    .map_or_else(CharStyle::default, |ch| ch.style),
                lines,
                spans,
                writing_mode: if vertical {
                    WritingMode::Vertical
                } else {
                    WritingMode::Horizontal
                },
                align: TextAlign::Left,
                leading: 0.0,
                first_line_indent: 0.0,
            })
        };
        regions.push(Region {
            id,
            parent: None,
            kind: RegionKind::Text,
            bbox,
            quad: Quad::from_rect(bbox),
            frame: Affine::IDENTITY,
            reading_order: order as u32,
            z_order: order as u32,
            children: Vec::new(),
            text,
            graphics: None,
            image: None,
            source: SourceRef {
                provider: "torcular-layout".into(),
                page: page.page,
                block: Some(order.to_string()),
                ..SourceRef::default()
            },
            confidence: 1.0,
            raw_label: None,
            attrs: None,
        });
    }

    let crop = page.page_box.crop;
    VisualPage {
        index: page.page,
        box_page: rect(crop),
        regions,
        reading_order,
    }
}

/// Build a one-page visual document.  Multi-page callers append pages to the
/// returned document.
pub fn visual_doc(page: &LayoutPage) -> VisualDoc {
    VisualDoc {
        fonts: page
            .fonts
            .iter()
            .map(|name| font_face(name.as_ref()))
            .collect(),
        pages: vec![visual_page(page)],
    }
}

fn style_spans(chars: &[Char]) -> Vec<StyleSpan> {
    let mut spans = Vec::new();
    let Some(first) = chars.first() else {
        return spans;
    };
    let mut start = 0usize;
    let mut key = (first.font, first.size, first.style);
    for (index, ch) in chars.iter().enumerate().skip(1) {
        let current = (ch.font, ch.size, ch.style);
        if current != key {
            spans.push(StyleSpan {
                start: start as u32,
                end: index as u32,
                font: key.0,
                size: key.1,
                style: key.2,
                tag: 0,
            });
            start = index;
            key = current;
        }
    }
    spans.push(StyleSpan {
        start: start as u32,
        end: chars.len() as u32,
        font: key.0,
        size: key.1,
        style: key.2,
        tag: 0,
    });
    spans
}
