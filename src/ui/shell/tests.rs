//! State tests for the application shell that do not require a window.

use super::Shell;

#[test]
fn new_shell_starts_without_a_status_message() {
    assert!(
        Shell::new().status().is_empty(),
        "the shell should start with an empty status region"
    );
}

#[test]
fn status_message_replaces_the_previous_value() {
    let mut shell = Shell::new();
    shell.set_status("Rendering previews");
    shell.set_status("3 of 9 previews ready");

    assert_eq!(
        shell.status(),
        "3 of 9 previews ready",
        "the newest status message should replace the previous one"
    );
}
