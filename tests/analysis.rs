//! External layout analysis import: the seam PP-OCR/PP-Structure feeds.

use torcular_docmodel::analysis::class_for_label;
use torcular_docmodel::{
    LayoutAnalysis, SemClass, SourceLine, SourcePage, SourceParagraph,
};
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
