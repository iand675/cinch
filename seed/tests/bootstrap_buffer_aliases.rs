//! Strict let definitions retain actual value identity through typed proof contexts.
mod common;
#[test]
fn buffer_aliases_keep_identity_and_do_not_borrow_other_buffer_facts() {
    let dir=common::project("buffer_aliases",&[
        ("cinch/check.cinch",include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch",include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/contracts.cinch",include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch",include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch",include_str!("../../compiler/cinch/interface.cinch")),
        ("Main.cinch",include_str!("../../compiler/programs/Run.SourceRefinements.cinch")),
    ]);
    let exe=common::build_refinement_checker(&dir,"buffer-aliases").expect("build independent Core alias checker");
    for (name,body,status) in [
        ("direct buffer",common::cinch_corpus::source("bootstrap_buffer_aliases", "buffer_aliases_keep_identity_and_do_not_borrow_other_buffer_facts"),0),
        ("strict buffer alias",common::cinch_corpus::source("bootstrap_buffer_aliases", "buffer_aliases_keep_identity_and_do_not_borrow_other_buffer_facts_2"),0),
        ("positive buffer alias","same: (extent b > 0) => (b: Bytes) -> { out: Nat | out > 0 }\n  same b = let alias = b in extent alias",0),
        ("precondition through alias","first: (i < extent b) => (b: Bytes) -> (i: Nat) -> Nat\n  first b i = i\n  same: (i < extent b) => (b: Bytes) -> (i: Nat) -> Nat\n  same b i = let alias = b in first alias i",0),
        ("different buffer alias","bad: (extent b > 0) => (b: Bytes) -> (c: Bytes) -> { out: Nat | out > 0 }\n  bad b c = let alias = c in extent alias",4),
        ("shadowed alias","bad: (extent b > 0) => (b: Bytes) -> (c: Bytes) -> { out: Nat | out > 0 }\n  bad b c = let alias = b in let alias = c in extent alias",4),
        ("wrong precondition buffer alias","first: (i < extent b) => (b: Bytes) -> (i: Nat) -> Nat\n  first b i = i\n  bad: (i < extent b) => (b: Bytes) -> (c: Bytes) -> (i: Nat) -> Nat\n  bad b c i = let alias = c in first alias i",4),
        ("refined buffer alias",common::cinch_corpus::source("bootstrap_buffer_aliases", "buffer_aliases_keep_identity_and_do_not_borrow_other_buffer_facts_3"),0),
        ("alias chain",common::cinch_corpus::source("bootstrap_buffer_aliases", "buffer_aliases_keep_identity_and_do_not_borrow_other_buffer_facts_4"),0),
    ] {
        let source=common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_buffer_aliases", "buffer_aliases_keep_identity_and_do_not_borrow_other_buffer_facts_5"), &[("_n_body", &(body).to_string())]);
        std::fs::write(dir.join("source.cinch"),&source).unwrap();
        let result=std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report=common::read_output(&dir,"refinement-report.txt");
        assert_eq!(result.status.code(),Some(status),"{name}; project {}\n{source}\n{report}\n{}",dir.display(),String::from_utf8_lossy(&result.stderr));
    }
    common::cleanup(&dir);
}
