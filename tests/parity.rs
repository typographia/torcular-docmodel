#![cfg(feature = "translation-doc-ir")]

use torcular_docmodel::doc_ir::{
    DocIr, ParagraphStatus, Seg, SemClass, SemPage, SourceLineSeed, SegText,
};
use torcular_docmodel::{PolicyAction, TransDoc, UnitKind, UnitStatus};
use torcular_layout::{
    Glyph, GlyphFlags, GlyphText, LayoutPage, PageBox, Point, Rect, TextDirection,
    MICRO_POINTS_PER_POINT as M, NO_MCID,
};

fn glyph(ch: char, x: i64) -> Glyph {
    Glyph {
        fill_rgb: [0, 0, 0],
        text: GlyphText::char(ch),
        text_object: 0,
        mcid: NO_MCID,
        marked: 0,
        font: 0,
        font_size: 12 * M,
        origin: Point::new(x, 100 * M),
        advance: Point::new(6 * M, 0),
        tfs: 12 * M,
        pen: Point::new(x, 100 * M),
        shift: Point::ZERO,
        trm: [12 * M, 0, 0, 12 * M],
        bbox_tight: Rect::new(x, 88 * M, x + 6 * M, 112 * M),
        dir: TextDirection::Ltr,
        vertical: false,
        rise: 0,
        flags: GlyphFlags::default(),
    }
}

fn page(index: u32, text: &str) -> LayoutPage {
    let mut page = LayoutPage::new(index, PageBox::default());
    page.fonts.push("F".into());
    let mut x = 10;
    let mut glyphs = Vec::new();
    for ch in text.chars() {
        glyphs.push(glyph(ch, x * M));
        x += 6;
    }
    page.set_glyphs(glyphs);
    page.group();
    page
}

fn plain(text: &SegText) -> String {
    text.segments
        .iter()
        .filter_map(|segment| match segment {
            Seg::Text(value) => Some(value.as_str()),
            Seg::Placeholder(_) => None,
        })
        .collect()
}

fn kind_of(class: SemClass) -> UnitKind {
    match class {
        SemClass::Body => UnitKind::Paragraph,
        SemClass::Heading => UnitKind::Heading,
        SemClass::Caption => UnitKind::Caption,
        SemClass::Footnote => UnitKind::Footnote,
        SemClass::Header => UnitKind::Header,
        SemClass::Footer => UnitKind::Footer,
        SemClass::Formula => UnitKind::Formula,
        SemClass::Table | SemClass::TableCell => UnitKind::TableCell,
        SemClass::ListItem => UnitKind::ListItem,
        SemClass::Reference => UnitKind::Reference,
        SemClass::Code => UnitKind::Code,
        SemClass::Abandon => UnitKind::Other,
    }
}

fn status_of(status: ParagraphStatus) -> UnitStatus {
    match status {
        ParagraphStatus::Pending => UnitStatus::Pending,
        ParagraphStatus::Translated | ParagraphStatus::OverflowContinued => UnitStatus::Translated,
        ParagraphStatus::Untranslated => UnitStatus::Skipped,
    }
}

fn assert_paragraph_matches_unit(paragraph: &torcular_docmodel::doc_ir::Paragraph, unit: &torcular_docmodel::TransUnit) {
    assert_eq!(unit.id, paragraph.id);
    assert_eq!(unit.page, paragraph.src_page);
    assert_eq!(unit.kind, kind_of(paragraph.class));
    assert_eq!(unit.status, status_of(paragraph.status));
    assert_eq!(unit.source.plain, plain(&paragraph.text));
    assert!((unit.size - paragraph.size_pt).abs() < 1e-9);

    let expected = paragraph.translation.as_ref().map(plain);
    assert_eq!(unit.target.as_ref().map(|target| target.plain.clone()), expected);

    let micro = M as f64;
    assert!((unit.constraints.rect.left - paragraph.region.left as f64 / micro).abs() < 1e-9);
    assert!((unit.constraints.rect.bottom - paragraph.region.bottom as f64 / micro).abs() < 1e-9);
    assert!((unit.constraints.rect.right - paragraph.region.right as f64 / micro).abs() < 1e-9);
    assert!((unit.constraints.rect.top - paragraph.region.top as f64 / micro).abs() < 1e-9);

    let mut expected_placeholders = Vec::new();
    let mut cursor = 0u32;
    for segment in &paragraph.text.segments {
        match segment {
            Seg::Text(value) => cursor += value.chars().count() as u32,
            Seg::Placeholder(placeholder) => {
                expected_placeholders.push((placeholder.text.clone(), cursor));
            }
        }
    }
    assert_eq!(unit.source.placeholders.len(), expected_placeholders.len());
    for (new, (text, offset)) in unit
        .source
        .placeholders
        .iter()
        .zip(expected_placeholders)
    {
        assert_eq!(new.text, text);
        assert_eq!(new.offset, offset);
    }
}

#[test]
fn legacy_paragraphs_and_units_agree_on_content_shape() {
    let first = page(1, "Hello");
    let second = page(2, "World");
    let ir = DocIr::from_layout_pages([&first, &second], &[792.0, 792.0]);
    let trans = TransDoc::from_layout_pages([&first, &second], &[792.0, 792.0]);

    let paragraphs: Vec<_> = ir.pages.iter().flat_map(|page| &page.paragraphs).collect();
    assert_eq!(trans.units.len(), paragraphs.len());
    assert!(!paragraphs.is_empty());
    for (paragraph, unit) in paragraphs.iter().zip(&trans.units) {
        assert_paragraph_matches_unit(paragraph, unit);
    }

    // An explicit placeholder survives both representations.
    let mut next_placeholder = 1u32;
    let text = SegText::from_source_lines(
        &[SourceLineSeed {
            text: "A [1] B",
            font: "F",
        }],
        &mut next_placeholder,
    );
    let mut paragraph = paragraphs[0].clone();
    paragraph.id = 99;
    paragraph.text = text;
    paragraph.translation = Some(SegText::plain("X"));
    let ir = DocIr {
        pages: vec![torcular_docmodel::doc_ir::SemPage {
            index: 1,
            size: [paragraph.region.right, paragraph.region.top],
            paragraphs: vec![paragraph.clone()],
        }],
        styles: ir.styles.clone(),
    };
    let trans = TransDoc::from_doc_ir(&ir);
    assert_eq!(trans.units.len(), 1);
    assert_paragraph_matches_unit(&paragraph, &trans.units[0]);
}

#[test]
fn every_sem_class_and_status_maps_to_its_unit_value() {
    fn manual(id: u32, class: SemClass, status: ParagraphStatus) -> torcular_docmodel::doc_ir::Paragraph {
        torcular_docmodel::doc_ir::Paragraph {
            id,
            src_page: 1,
            blocks: Vec::new(),
            region: Rect::new(0, 0, 100 * M, 50 * M),
            size_pt: 12.0,
            style_id: 0,
            class,
            text: SegText::plain(format!("text-{id}")),
            translation: None,
            fit: None,
            status,
            line_anchored: false,
            has_vertical_line: false,
        }
    }

    let classes = [
        SemClass::Body,
        SemClass::Heading,
        SemClass::Caption,
        SemClass::Footnote,
        SemClass::Header,
        SemClass::Footer,
        SemClass::Formula,
        SemClass::Table,
        SemClass::TableCell,
        SemClass::ListItem,
        SemClass::Abandon,
        SemClass::Reference,
        SemClass::Code,
    ];
    let paragraphs: Vec<_> = classes
        .iter()
        .enumerate()
        .map(|(index, class)| manual(index as u32 + 1, *class, ParagraphStatus::Pending))
        .collect();
    let ir = DocIr {
        pages: vec![SemPage {
            index: 1,
            size: [612 * M, 792 * M],
            paragraphs,
        }],
        styles: Vec::new(),
    };
    let trans = TransDoc::from_doc_ir(&ir);
    assert_eq!(trans.units.len(), classes.len());
    for (unit, class) in trans.units.iter().zip(classes) {
        assert_eq!(unit.kind, kind_of(class));
        let skip = matches!(
            class,
            SemClass::Header
                | SemClass::Footer
                | SemClass::Formula
                | SemClass::Code
                | SemClass::Abandon
                | SemClass::Table
        );
        assert_eq!(
            unit.policy.action,
            if skip {
                PolicyAction::Skip
            } else {
                PolicyAction::Translate
            },
            "policy for {class:?}"
        );
        assert_eq!(unit.status, UnitStatus::Pending);
    }

    let statuses = [
        (ParagraphStatus::Pending, UnitStatus::Pending),
        (ParagraphStatus::Translated, UnitStatus::Translated),
        (ParagraphStatus::OverflowContinued, UnitStatus::Translated),
        (ParagraphStatus::Untranslated, UnitStatus::Skipped),
    ];
    for (index, (legacy, expected)) in statuses.iter().enumerate() {
        let ir = DocIr {
            pages: vec![SemPage {
                index: 1,
                size: [612 * M, 792 * M],
                paragraphs: vec![manual(
                    index as u32 + 1,
                    SemClass::Body,
                    *legacy,
                )],
            }],
            styles: Vec::new(),
        };
        let trans = TransDoc::from_doc_ir(&ir);
        assert_eq!(trans.units[0].status, *expected);
    }
}

