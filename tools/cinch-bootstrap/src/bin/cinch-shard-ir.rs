//! Pure-std replacement for tooling/shard_ir.py (clang-wrapper mode).
use std::env;
use std::process::ExitCode;

use cinch_bootstrap::shard_ir;

fn main() -> ExitCode {
    let argv: Vec<String> = env::args().skip(1).collect();
    let code = shard_ir::clang_main(&argv);
    ExitCode::from((code & 0xff) as u8)
}
