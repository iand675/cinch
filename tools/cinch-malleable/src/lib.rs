pub mod drive;
pub mod editor;
pub mod editor_tests;
pub mod engine;
pub mod engine_tests;
pub mod gate;
pub mod lexer;
pub mod lsp;
pub mod lsp_tests;
pub mod native_tests;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
static SERIAL: AtomicU64 = AtomicU64::new(0);
/// Private scratch directory, removed even when an operation fails.
pub struct Scratch {
    pub path: PathBuf,
}
impl Scratch {
    pub fn new(label: &str) -> std::io::Result<Self> {
        loop {
            let path = std::env::temp_dir().join(format!(
                "cinch-{label}-{}-{}",
                std::process::id(),
                SERIAL.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn all_engine_behaviors() {
        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../experiments/malleable-syntax");
        assert!(crate::engine_tests::run_tests(&here).unwrap() >= 21);
    }
}
