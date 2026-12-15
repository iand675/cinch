//! The bootstrap contract: the shared AST and report modules compile, run
//! and answer questions about themselves, so every later rung can be built
//! against a verified interface. A failure of this test means the contract
//! changed shape, not that a rung is wrong.

mod common;

const AST_SRC: &str = include_str!("../../compiler/cinch/ast.cinch");
const REPORT_SRC: &str = include_str!("../../compiler/cinch/report.cinch");

fn main_src() -> &'static str {
    common::cinch_corpus::source("bootstrap_contract", "main")
}

#[test]
fn the_shared_contract_compiles_and_answers() {
    let dir = common::project(
        "contract",
        &[
            ("cinch/ast.cinch", AST_SRC),
            ("cinch/report.cinch", REPORT_SRC),
            ("main.cinch", main_src()),
        ],
    );
    let code = common::run(&dir, "main.cinch");
    common::cleanup(&dir);
    assert_eq!(code, 0, "contract program: the failing assertion's bit (1 unmodeled, 2 name, 3 span start, 4 span end, 5 line, 6 render)");
}
