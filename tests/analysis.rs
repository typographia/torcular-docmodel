//! External layout analysis import: the seam PP-OCR/PP-Structure feeds.

use torcular_docmodel::analysis::{class_for_label, heuristic, label_for_class};
use torcular_docmodel::{
    LayoutAnalysis, SemClass, SourceLine, SourcePage, SourceParagraph, SourceRun,
};
use torcular_layout::PageRules;
use torcular_layout::{Rect, MICRO_POINTS_PER_POINT};

const M: i64 = MICRO_POINTS_PER_POINT;

fn paragraph(id: u32, bottom_pt: i64, text: &str) -> SourceParagraph {
    SourceParagraph {
        id,
        region: Rect::new(0, bottom_pt * M, 100 * M, (bottom_pt + 20) * M),
        size_pt: 10.0,
        class: SemClass::Body,
        text: text.to_string(),
        line_anchored: false,
        has_vertical_line: false,
    }
}

fn line(text: &str, baseline_pt: i64) -> SourceLine {
    SourceLine {
        text: text.to_string(),
        x_pt: 0.0,
        baseline_pt: baseline_pt as f64,
        width_pt: 100.0,
        segments: Vec::new(),
        fill_rgb: [0, 0, 0],
        runs_typography: Vec::new(),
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
fn neutral_json_parses_and_maps_detector_labels() {
    let json = r#"{
        "pages": [{
            "regions": [
                {"label": "title", "bbox": [0, 700, 612, 740], "order": 0},
                {"label": "text", "bbox": [0, 600, 612, 690], "order": 1},
                {"label": "figure", "bbox": [0, 400, 300, 580]}
            ],
            "tables": [{
                "bbox": [10, 100, 310, 160],
                "cells": [
                    {"bbox": [10, 100, 160, 160]},
                    {"bbox": [160, 100, 310, 160]}
                ]
            }]
        }]
    }"#;
    let analysis: LayoutAnalysis = serde_json::from_str(json).expect("parse");
    let page = analysis.page(1).expect("page by position");
    assert_eq!(page.regions.len(), 3);
    assert_eq!(class_for_label("title"), Some(SemClass::Heading));
    assert_eq!(class_for_label("text_block"), Some(SemClass::Body));
    assert_eq!(class_for_label("figure"), Some(SemClass::Abandon));
    assert_eq!(class_for_label("unknown-label"), None);

    let grids = page.table_grids();
    assert_eq!(grids.len(), 1);
    assert_eq!(grids[0].cells.len(), 2);
    // Row/column were derived from the cell geometry.
    let mut columns: Vec<u32> = grids[0].cells.iter().map(|cell| cell.column).collect();
    columns.sort_unstable();
    assert_eq!(columns, vec![0, 1]);
    assert!(grids[0].cells.iter().all(|cell| cell.row == 0));
}

#[test]
fn analysis_overrides_classes_and_reading_order() {
    let mut page = SourcePage {
        index: 1,
        size: [612 * M, 792 * M],
        paragraphs: vec![
            paragraph(1, 200, "Body A"),
            paragraph(2, 150, "Title"),
            paragraph(3, 100, "Body B"),
        ],
        lines: vec![
            vec![line("Body A", 210)],
            vec![line("Title", 160)],
            vec![line("Body B", 110)],
        ],
    };
    let json = r#"{
        "pages": [{
            "page": 1,
            "regions": [
                {"label": "text", "bbox": [0, 200, 100, 220], "order": 1},
                {"label": "title", "bbox": [0, 150, 100, 170], "order": 0},
                {"label": "text", "bbox": [0, 100, 100, 120], "order": 2}
            ]
        }]
    }"#;
    let analysis: LayoutAnalysis = serde_json::from_str(json).expect("parse");
    let analyzed = analysis.page(1).expect("page");
    analyzed.apply(&mut page);

    assert_eq!(page.paragraphs[0].class, SemClass::Heading);
    assert_eq!(page.paragraphs[1].class, SemClass::Body);
    assert_eq!(page.paragraphs[2].class, SemClass::Body);
    // Reading order came from the analysis, and the lines moved with the
    // paragraphs.
    let texts: Vec<&str> = page.paragraphs.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(texts, vec!["Title", "Body A", "Body B"]);
    assert_eq!(page.lines[0][0].text, "Title");
    assert_eq!(page.lines[1][0].text, "Body A");
}

#[test]
fn labels_round_trip_for_every_classifiable_region() {
    let classes = [
        SemClass::Body,
        SemClass::Heading,
        SemClass::Caption,
        SemClass::Footnote,
        SemClass::Header,
        SemClass::Footer,
        SemClass::Formula,
        SemClass::ListItem,
        SemClass::Reference,
        SemClass::Code,
        SemClass::Abandon,
    ];
    for class in classes {
        assert_eq!(
            class_for_label(label_for_class(class)),
            Some(class),
            "round trip for {class:?}"
        );
    }
    // DocLayNet / MinerU spellings land on the same classes.
    assert_eq!(class_for_label("page-footer"), Some(SemClass::Footer));
    assert_eq!(class_for_label("section_header"), Some(SemClass::Heading));
    assert_eq!(class_for_label("picture"), Some(SemClass::Abandon));
    assert_eq!(class_for_label("aside_text"), Some(SemClass::Footer));
    assert_eq!(class_for_label("ref_text"), Some(SemClass::Reference));
    assert_eq!(class_for_label("table_footnote"), Some(SemClass::Caption));
    assert_eq!(class_for_label("page_footnote"), Some(SemClass::Footnote));
}

fn run(text: &str, x: f64, advance: f64) -> SourceRun {
    SourceRun {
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

#[test]
fn heuristic_analysis_labels_paragraphs_and_derives_rule_tables() {
    let mut lines = Vec::new();
    for (baseline, left, right) in [(30.0, "Header", "A"), (10.0, "First", "second")] {
        let mut line = line(left, baseline as i64);
        line.text = format!("{left} {right}");
        line.runs_typography = vec![
            run(left, 4.0, 20.0),
            run(right, 60.0, 25.0),
        ];
        lines.push(line);
    }
    let page = SourcePage {
        index: 1,
        size: [612 * M, 792 * M],
        paragraphs: vec![SourceParagraph {
            id: 0,
            region: Rect::new(0, 0, 100 * M, 40 * M),
            size_pt: 10.0,
            class: SemClass::Body,
            text: "Header A First second".into(),
            line_anchored: true,
            has_vertical_line: false,
        }],
        lines: vec![lines],
    };
    let rules = PageRules {
        horizontal: vec![
            (0, 100 * M, 0),
            (0, 100 * M, 20 * M),
            (0, 100 * M, 40 * M),
        ],
        vertical: vec![
            (0, 40 * M, 0),
            (0, 40 * M, 50 * M),
            (0, 40 * M, 100 * M),
        ],
    };
    let analyzed = heuristic::analyze_page(&page, &rules);
    assert_eq!(analyzed.page, Some(1));
    assert_eq!(analyzed.regions.len(), 1);
    assert_eq!(analyzed.regions[0].label, "text");
    assert_eq!(analyzed.regions[0].order, Some(0));
    assert_eq!(analyzed.tables.len(), 1, "the ruled 2x2 table is found");
    let grids = analyzed.table_grids();
    assert_eq!(grids.len(), 1);
    assert_eq!(grids[0].cells.len(), 4);
    let mut positions: Vec<(u32, u32)> =
        grids[0].cells.iter().map(|cell| (cell.row, cell.column)).collect();
    positions.sort_unstable();
    assert_eq!(positions, vec![(0, 0), (0, 1), (1, 0), (1, 1)]);
}


#[test]
fn partial_reading_order_keeps_builder_order() {
    let mut page = SourcePage {
        index: 1,
        size: [612 * M, 792 * M],
        paragraphs: vec![
            paragraph(1, 200, "Body A"),
            paragraph(2, 150, "Title"),
            paragraph(3, 100, "Uncovered footer"),
        ],
        lines: vec![
            vec![line("Body A", 210)],
            vec![line("Title", 160)],
            vec![line("Uncovered footer", 110)],
        ],
    };
    // The detector orders only the first two paragraphs; the third is not
    // covered, so applying the order would push it last wrongly.
    let json = r#"{
        "pages": [{
            "page": 1,
            "regions": [
                {"label": "text", "bbox": [0, 200, 100, 220], "order": 1},
                {"label": "title", "bbox": [0, 150, 100, 170], "order": 0}
            ]
        }]
    }"#;
    let analysis: LayoutAnalysis = serde_json::from_str(json).expect("parse");
    analysis.page(1).expect("page").apply(&mut page);
    let texts: Vec<&str> = page.paragraphs.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(texts, vec!["Body A", "Title", "Uncovered footer"]);
    // Classification still applied even though the order was not.
    assert_eq!(page.paragraphs[1].class, SemClass::Heading);
}


#[test]
fn ocr_lines_fill_a_textless_page() {
    let mut page = SourcePage {
        index: 1,
        size: [612 * M, 792 * M],
        paragraphs: Vec::new(),
        lines: Vec::new(),
    };
    let json = r#"{
        "pages": [{
            "page": 1,
            "regions": [{
                "label": "text",
                "bbox": [70, 600, 520, 680],
                "order": 0,
                "lines": [
                    {"bbox": [72, 640, 480, 660], "text": "Hello OCR world"},
                    {"bbox": [72, 610, 300, 630], "text": "second line"}
                ]
            }]
        }]
    }"#;
    let analysis: LayoutAnalysis = serde_json::from_str(json).expect("parse");
    analysis.page(1).expect("page").apply(&mut page);
    assert_eq!(page.paragraphs.len(), 1);
    let paragraph = &page.paragraphs[0];
    assert_eq!(paragraph.text, "Hello OCR world second line");
    assert_eq!(paragraph.class, SemClass::Body);
    assert!(paragraph.size_pt > 10.0, "size follows the line box");
    assert_eq!(page.lines[0].len(), 2);
    assert_eq!(page.lines[0][0].text, "Hello OCR world");
}

#[test]
fn ocr_lines_do_not_overwrite_reader_text() {
    let mut page = SourcePage {
        index: 1,
        size: [612 * M, 792 * M],
        paragraphs: vec![paragraph(1, 600, "Reader text")],
        lines: vec![vec![line("Reader text", 610)]],
    };
    let json = r#"{
        "pages": [{
            "page": 1,
            "regions": [{
                "label": "text",
                "bbox": [0, 600, 100, 620],
                "lines": [{"bbox": [0, 600, 100, 620], "text": "OCR guess"}]
            }]
        }]
    }"#;
    let analysis: LayoutAnalysis = serde_json::from_str(json).expect("parse");
    analysis.page(1).expect("page").apply(&mut page);
    assert_eq!(page.paragraphs.len(), 1);
    assert_eq!(page.paragraphs[0].text, "Reader text");
}


#[test]
fn ocr_lines_fill_an_empty_paragraph() {
    let mut page = SourcePage {
        index: 1,
        size: [612 * M, 792 * M],
        paragraphs: vec![paragraph(1, 600, "")],
        lines: vec![Vec::new()],
    };
    let json = r#"{
        "pages": [{
            "page": 1,
            "regions": [{
                "label": "text",
                "bbox": [0, 600, 100, 620],
                "lines": [{"bbox": [0, 600, 100, 620], "text": "Filled by OCR"}]
            }]
        }]
    }"#;
    let analysis: LayoutAnalysis = serde_json::from_str(json).expect("parse");
    analysis.page(1).expect("page").apply(&mut page);
    assert_eq!(page.paragraphs.len(), 1, "no duplicate synthesized paragraph");
    assert_eq!(page.paragraphs[0].text, "Filled by OCR");
    assert_eq!(page.lines[0].len(), 1);
    assert_eq!(page.lines[0][0].text, "Filled by OCR");
}


#[test]
fn ocr_region_next_to_reader_text_adds_only_the_uncovered_block() {
    let mut page = SourcePage {
        index: 1,
        size: [612 * M, 792 * M],
        paragraphs: vec![paragraph(1, 600, "Reader text")],
        lines: vec![vec![line("Reader text", 610)]],
    };
    let json = r#"{
        "pages": [{
            "page": 1,
            "regions": [
                {"label": "text", "bbox": [0, 600, 100, 620],
                 "lines": [{"bbox": [0, 600, 100, 620], "text": "OCR guess"}]},
                {"label": "caption", "bbox": [0, 500, 100, 520], "order": 1,
                 "lines": [{"bbox": [0, 500, 100, 520], "text": "New caption block"}]}
            ]
        }]
    }"#;
    let analysis: LayoutAnalysis = serde_json::from_str(json).expect("parse");
    analysis.page(1).expect("page").apply(&mut page);
    assert_eq!(page.paragraphs.len(), 2);
    assert_eq!(page.paragraphs[0].text, "Reader text");
    assert_eq!(page.paragraphs[1].text, "New caption block");
    assert_eq!(page.paragraphs[1].class, SemClass::Caption);
}

