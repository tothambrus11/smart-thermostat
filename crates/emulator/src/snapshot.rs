//! Screen snapshots: the frame as ASCII art, compared with a file under
//! `tests/snapshots/`. Run with `UPDATE_SNAPSHOTS=1` to write new ones.

use std::path::PathBuf;
use thermo_gfx::Frame;

/// Compares `frame` with the snapshot `name`; panics with both pictures if
/// they differ.
pub fn assert_snapshot(name: &str, frame: &Frame) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("snapshots");
    let path = dir.join(format!("{name}.txt"));
    let actual = crate::screen::ascii(frame);
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        std::fs::create_dir_all(&dir).expect("create snapshot directory");
        std::fs::write(&path, &actual).expect("write snapshot");
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!(
            "missing snapshot {}; run with UPDATE_SNAPSHOTS=1",
            path.display()
        )
    });
    if expected.replace("\r\n", "\n") != actual {
        panic!(
            "screen differs from snapshot {name}\n--- expected\n{expected}\n--- actual\n{actual}"
        );
    }
}
