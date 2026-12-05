//! Overflow continuations: the page pair an overflowing unit leaves behind.

use torcular_docmodel::{
    TaggedText, TransDoc, TransUnit, UnitStatus,
};

fn translated_unit(id: u32, page: u32) -> TransUnit {
    TransUnit {
        id,
        page,
        target: Some(TaggedText {
            plain: "target".into(),
            ..TaggedText::default()
        }),
        status: UnitStatus::Translated,
        ..TransUnit::default()
    }
}

#[test]
fn overflow_appends_a_linked_continuation_and_pair() {
    let mut doc = TransDoc {
        units: vec![translated_unit(1, 3)],
        ..TransDoc::default()
    };
    let id = doc
        .push_overflow_continuation(
            1,
            3,
            vec!["tail one".into()],
            vec!["rem one".into(), "rem two".into()],
            "left".into(),
            "right".into(),
        )
        .expect("linked continuation");

    assert_eq!(id, 2, "new unit id follows the document maximum");
    assert_eq!(doc.units[0].continuation, Some(2));
    let continuation = &doc.units[1];
    assert_eq!(continuation.id, 2);
    assert_eq!(continuation.page, 3);
    assert_eq!(continuation.source.plain, "tail one");
    assert_eq!(
        continuation.target.as_ref().expect("remainder").plain,
        "rem one rem two"
    );
    assert_eq!(continuation.status, UnitStatus::Translated);
    assert!(continuation.cell.is_none(), "padding pages are not cells");

    assert_eq!(doc.pairs.len(), 1);
    let pair = &doc.pairs[0];
    assert_eq!((pair.page, pair.unit, pair.continuation), (3, 1, 2));
    assert_eq!(pair.left_label, "left");
    assert_eq!(pair.right_label, "right");
    assert_eq!(pair.target_lines.len(), 2);
    assert_eq!(pair.source_lines, vec!["tail one".to_string()]);
}

fn unit_with_text(id: u32, page: u32, text: &str) -> TransUnit {
    let mut unit = translated_unit(id, page);
    unit.source.plain = text.to_string();
    unit
}

#[test]
fn cross_page_continuations_link_mid_sentence_units() {
    let mut doc = TransDoc {
        units: vec![
            unit_with_text(1, 1, "This sentence runs on"),
            unit_with_text(2, 2, "into the next page"),
        ],
        ..TransDoc::default()
    };
    assert_eq!(doc.link_cross_page_continuations(), 1);
    assert_eq!(doc.units[0].continuation, Some(2));
    assert!(doc.units[1].continuation.is_none(), "links go forward only");
}

#[test]
fn terminal_punctuation_stops_a_link() {
    let mut doc = TransDoc {
        units: vec![
            unit_with_text(1, 1, "The paragraph is done."),
            unit_with_text(2, 2, "another paragraph starts"),
        ],
        ..TransDoc::default()
    };
    assert_eq!(doc.link_cross_page_continuations(), 0);
    assert!(doc.units[0].continuation.is_none());
}

#[test]
fn cells_and_untranslated_units_never_join() {
    let mut cell = unit_with_text(2, 2, "into the next page");
    cell.kind = torcular_docmodel::UnitKind::TableCell;
    let mut doc = TransDoc {
        units: vec![unit_with_text(1, 1, "This sentence runs on"), cell],
        ..TransDoc::default()
    };
    assert_eq!(doc.link_cross_page_continuations(), 0);

    // Untranslated units (no target) are not continuation ends either.
    let mut untranslated = unit_with_text(3, 3, "This sentence runs on");
    untranslated.target = None;
    let mut doc = TransDoc {
        units: vec![untranslated, unit_with_text(4, 4, "into the next page")],
        ..TransDoc::default()
    };
    assert_eq!(doc.link_cross_page_continuations(), 0);
}

#[test]
fn unknown_units_do_not_create_pairs() {
    let mut doc = TransDoc::default();
    assert!(doc
        .push_overflow_continuation(9, 1, Vec::new(), Vec::new(), String::new(), String::new())
        .is_none());
    assert!(doc.pairs.is_empty());
    assert!(doc.units.is_empty());
}
