//! Tests for operation registration ownership.
use melcora_lib::operations::OperationRegistry;
#[test]
fn completed_old_operation_does_not_remove_new_control() {
    let state = OperationRegistry::default();
    let old = state.register_operation("regression");
    let new = state.register_operation("regression");
    let token = new.token();
    drop(old);
    assert!(state.cancel_operation("regression"));
    assert!(token.is_cancelled());
}

#[test]
fn cleanup_excludes_new_operations_until_resources_are_released() {
    let registry = OperationRegistry::default();
    let operation = registry.try_register_operation("main::converter:one");
    assert!(operation.is_ok());
    assert!(registry.reserve_cleanup().is_err());
    assert!(
        registry
            .try_register_operation("main::converter:two")
            .is_err()
    );
    drop(operation);
    let cleanup = registry.reserve_cleanup();
    assert!(cleanup.is_ok());
    assert!(
        registry
            .try_register_operation("main::converter:two")
            .is_err()
    );
    drop(cleanup);
    assert!(
        registry
            .try_register_operation("main::converter:two")
            .is_ok()
    );
}

#[test]
fn late_cancellation_cannot_reach_another_run_or_window() {
    let registry = OperationRegistry::default();
    let first = registry.try_register_operation("main::converter:old");
    assert!(first.is_ok());
    drop(first);
    let current = registry.try_register_operation("main::converter:new");
    assert!(current.is_ok());
    assert!(!registry.cancel_operation("main::converter:old"));
    assert!(!registry.cancel_operation("other::converter:new"));
    assert!(registry.cancel_operation("main::converter:new"));
}
