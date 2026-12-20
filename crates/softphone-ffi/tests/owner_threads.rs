//! 1.8 (handle-level half): create/use/destroy cycles leak no owner threads.
//! Own test binary on purpose: `live_owner_threads` is process-global, so
//! this assertion is only deterministic without parallel tests spawning
//! handles in the same process.

use softphone_ffi::{live_owner_threads, MemStore, NullEngine, PhoneHandle};

#[test]
fn repeated_spawn_shutdown_leaves_no_owner_threads() {
    let before = live_owner_threads();
    for i in 0..5 {
        let dir =
            std::env::temp_dir().join(format!("softphone-ffi-leak-{i}-{}", std::process::id()));
        let phone = softphone_core::phone::Phone::new(Box::new(NullEngine::default()));
        let h = PhoneHandle::spawn_test(phone, dir, MemStore::default()).unwrap();
        assert_eq!(
            live_owner_threads(),
            before + 1,
            "spawn starts one owner thread"
        );
        h.shutdown();
        assert_eq!(
            live_owner_threads(),
            before,
            "shutdown must join the owner thread"
        );
    }
}
