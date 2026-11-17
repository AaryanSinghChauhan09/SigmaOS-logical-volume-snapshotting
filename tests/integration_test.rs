//! Integration tests for SigmaOS-logical-volume-snapshotting.

use sigmaos_logical_volume_snapshotting_lib::Component;

#[test]
fn component_initialises_and_runs() {
    let mut c = Component::new();
    c.init().expect("init should succeed");
    c.run().expect("run should succeed after init");
}
