//! Integration tests for `Text.Log.Slog` and `Effect.Log.Slog` (Go `log/slog` and `log`).
mod common;

#[test]
fn slog_declarations_have_canonical_documentation() {
    common::assert_documented("Text.Log.Slog", include_str!("../prelude/text/log/slog.cinch"));
    common::assert_documented("Effect.Log.Slog", include_str!("../prelude/effect/log/slog.cinch"));
}

#[test]
fn slog_text_json_groups_levels_and_classic_log_work() {
    let dir = common::project(
        "slog",
        &[
            ("text/builder.cinch", include_str!("../prelude/text/builder.cinch")),
            ("effect/stream.cinch", include_str!("../prelude/effect/stream.cinch")),
            ("effect/log.cinch", include_str!("../prelude/effect/log.cinch")),
            ("text/log/slog.cinch", include_str!("../prelude/text/log/slog.cinch")),
            ("effect/log/slog.cinch", include_str!("../prelude/effect/log/slog.cinch")),
            ("Main.cinch", main_src_src()),
        ],
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 200);
    common::cleanup(&dir);
}

fn main_src_src() -> &'static str {
    common::cinch_corpus::source("lib_slog", "main_src")
}
