//! Local CLI smoke-test utility example for `eisler-core`.
//! Accepts ANY user-supplied `.brd`, `.zip`, or project directory via argv[1]
//! and prints parsed byte coverage, layer stackup, and entity statistics.

use eisler_core::load_project_from_path;

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: inspect_board <path-to-.brd-or-.zip-or-folder>");
    let start = std::time::Instant::now();
    let project = load_project_from_path(&path).expect("failed to load PCB project");
    let elapsed = start.elapsed();
    let summary = project.board.summary();
    println!("Loaded in {:.1} ms", elapsed.as_secs_f64() * 1000.0);
    println!("{}", serde_json::to_string_pretty(&summary).unwrap());
}
