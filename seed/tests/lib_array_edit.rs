//! Persistent array edits preserve input values through overlap and failed bounds.
mod common;

#[test]
fn persistent_range_edits_and_compaction() {
    let dir = common::project("array_edit", &[
        ("data/array.cinch", include_str!("../prelude/data/array.cinch")),
        ("data/array/edit.cinch", include_str!("../prelude/data/array/edit.cinch")),
        ("Main.cinch", include_str!("fixtures/array-edit-consumer.cinch")),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}
