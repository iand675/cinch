//! Source copies of family homes participate in interface dependency order.
mod common;


#[test]
fn source_family_homes_precede_embedded_consumers_with_checked_hashes() {
    let cases: &[(&str, &[(&str, &str)], &str, &str, &str)] = &[
        (
            "core",
            &[("data/core.cinch", include_str!("../prelude/data/core.cinch"))],
            "Data.Core",
            "Data.Nat",
            "import data/core\nmain: Int\nmain = case Some (42: Int) of Some value -> value; None -> 1\n",
        ),
        (
            "ordering",
            &[("data/ordering.cinch", include_str!("../prelude/data/ordering.cinch"))],
            "Data.Ordering",
            "Relation.Ord",
            "import data/ordering\nmain: Int\nmain = case LT of LT -> 42; _ -> 1\n",
        ),
        (
            "category",
            &[
                ("Functor.cinch", include_str!("../prelude/category/functor.cinch")),
                ("Applicative.cinch", include_str!("../prelude/category/applicative.cinch")),
            ],
            "Category.Applicative",
            "Category.Traversable",
            "import category/functor\nimport category/applicative\nmain: Int\nmain = 0\n",
        ),
        (
            "algebra",
            &[
                ("Semigroup.cinch", include_str!("../prelude/algebra/semigroup.cinch")),
                ("Monoid.cinch", include_str!("../prelude/algebra/monoid.cinch")),
            ],
            "Algebra.Monoid",
            "Category.Foldable",
            "import algebra/semigroup\nimport algebra/monoid\nmain: Int\nmain = 0\n",
        ),
    ];
    for &(tag, sources, provider, consumer, main) in cases {
        let mut files = sources.to_vec();
        files.push(("Main.cinch", main));
        let dir = common::project(tag, &files);
        common::check(&dir, "Main.cinch").expect("check source family replacements");
        let mut interfaces = common::project_interfaces(&dir, "Main.cinch").unwrap();
        interfaces.sort_by(|a, b| a.module.cmp(&b.module));
        cinch::interface::verify_chain(&interfaces)
            .expect("all recorded dependency hashes are checked");
        let defining = interfaces
            .iter()
            .find(|iface| iface.module == provider)
            .unwrap();
        let consuming = interfaces
            .iter()
            .find(|iface| iface.module == consumer)
            .unwrap();
        assert!(consuming
            .imports
            .iter()
            .any(|reference| reference.module == provider
                && reference.iface_hash == defining.iface_hash()));
        assert!(
            !defining
                .imports
                .iter()
                .any(|reference| reference.module == "Prelude"),
            "a family home must not acquire a facade back-edge when copied to disk"
        );
        common::cleanup(&dir);
    }
}
