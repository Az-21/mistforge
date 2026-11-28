//! Cancellation visibility tests.

use std::sync::{Arc, Barrier};
use std::thread;

use super::CancelToken;

#[test]
fn a_new_token_is_running() {
    assert!(
        !CancelToken::new().is_cancelled(),
        "a fresh token should allow work to continue"
    );
}

#[test]
fn a_pre_cancelled_token_is_observed_immediately() {
    let token = CancelToken::new();
    token.cancel();

    assert!(
        token.is_cancelled(),
        "cancellation should be visible on the original token"
    );
}

#[test]
fn a_racing_clone_observes_cancellation() {
    let token = CancelToken::new();
    let worker_token = token.clone();
    let barrier = Arc::new(Barrier::new(2));
    let worker_barrier = Arc::clone(&barrier);

    let handle = thread::spawn(move || {
        worker_barrier.wait();
        worker_token.is_cancelled()
    });

    token.cancel();
    barrier.wait();
    let observed = handle.join().expect("the worker thread should finish");

    assert!(
        observed,
        "a clone must observe cancellation requested by another handle"
    );
}
