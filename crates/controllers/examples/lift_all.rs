//! Lifts every bundled Mixxx MIDI mapping and prints how many scripted
//! messages became plain bindings (see `src/lift.rs`):
//!
//!     cargo run --release -p opendj-controllers --example lift_all [-- <file…>]

use std::sync::Arc;
use std::time::Instant;

use opendj_control::ControlRegistry;
use opendj_controllers::{default_mappings_dir, lift, Mapping};

fn main() {
    let template = ControlRegistry::new();
    // Creates every engine control; the engine itself isn't run.
    std::mem::forget(opendj_engine::engine::Engine::new(&template, 44_100.0));
    let registry = || -> Arc<ControlRegistry> { lift::copy_registry(&template) };
    let dir = default_mappings_dir().unwrap();
    let wanted: Vec<String> = std::env::args().skip(1).collect();
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.to_string_lossy().ends_with(".midi.xml"))
        .filter(|p| {
            wanted.is_empty()
                || wanted.iter().any(|w| {
                    p.file_name()
                        .unwrap()
                        .to_string_lossy()
                        .contains(w.as_str())
                })
        })
        .collect();
    files.sort();
    let (mut scripted, mut lifted) = (0, 0);
    let start = Instant::now();
    for f in &files {
        let t = Instant::now();
        let Ok(m) = Mapping::load(f) else { continue };
        let r = lift::lift(&m, &registry);
        scripted += r.scripted;
        lifted += r.lifted.len();
        println!(
            "{:<50} {:>4} / {:>4}  {:>6} ms",
            f.file_name().unwrap().to_string_lossy(),
            r.lifted.len(),
            r.scripted,
            t.elapsed().as_millis()
        );
    }
    println!(
        "\n{} files: {lifted} of {scripted} scripted messages lifted in {:.1} s",
        files.len(),
        start.elapsed().as_secs_f64()
    );
}
