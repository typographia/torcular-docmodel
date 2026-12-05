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

#[test]
fn unknown_units_do_not_create_pairs() {
    let mut doc = TransDoc::default();
    assert!(doc
        .push_overflow_continuation(9, 1, Vec::new(), Vec::new(), String::new(), String::new())
        .is_none());
    assert!(doc.pairs.is_empty());
    assert!(doc.units.is_empty());
}
