//! SigmaOS-logical-volume-snapshotting — thin CLI entry point.
//!
//! The library lives in `src/lib.rs`; this binary only wires argv/stdout.

use sigmaos_logical_volume_snapshotting_lib::Component;

fn main() {
    let mut component = Component::new();
    if let Err(e) = component.init().and_then(|_| component.run()) {
        eprintln!("SigmaOS-logical-volume-snapshotting: {e}");
        std::process::exit(1);
    }
    println!("SigmaOS-logical-volume-snapshotting: ok");
}
