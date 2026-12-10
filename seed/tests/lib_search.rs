//! Public binary-search callbacks over virtual indexed sequences.
mod common;

#[test]
fn binary_search_boundaries_duplicates_and_callback_effects() {
    let dir = common::project("index_search", &[
        ("data/search.cinch", include_str!("../prelude/data/search.cinch")),
        ("data/mutable/var.cinch", include_str!("../prelude/data/mutable/var.cinch")),
        ("Main.cinch", include_str!("fixtures/search-consumer.cinch")),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}

#[test]
fn array_search_uses_element_order_and_short_circuits_callbacks() {
    let dir = common::project("array_search", &[
        ("data/search.cinch", include_str!("../prelude/data/search.cinch")),
        ("data/array.cinch", include_str!("../prelude/data/array.cinch")),
        ("data/array/search.cinch", include_str!("../prelude/data/array/search.cinch")),
        ("data/compare.cinch", include_str!("../prelude/data/compare.cinch")),
        ("data/mutable/var.cinch", include_str!("../prelude/data/mutable/var.cinch")),
        ("Main.cinch", include_str!("fixtures/array-search-consumer.cinch")),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}
