//! Tests for the single-field settings file and its fallback behavior.

use std::fs;

use tempfile::tempdir;

use super::{Settings, SettingsError};

#[test]
fn export_directory_round_trips_through_the_settings_file() {
    let temporary = tempdir().expect("settings tests need a temporary directory");
    let config_path = temporary.path().join("nested").join("settings.json");
    let pictures = temporary.path().join("Pictures");
    let chosen = temporary.path().join("Wallpapers");

    let mut settings = Settings::load_from(config_path.clone(), Some(pictures)).into_settings();
    settings.set_export_directory(Some(chosen.clone()));
    settings
        .save()
        .expect("settings should save to a temporary path");

    let reloaded = Settings::load_from(config_path, Some(temporary.path().join("Fallback")));
    assert!(
        reloaded.error().is_none(),
        "a valid settings file should load without a fallback error"
    );
    assert_eq!(
        reloaded.settings().export_directory(),
        Some(chosen.as_path()),
        "the saved export directory should survive a round trip"
    );
}

#[test]
fn missing_file_selects_pictures_without_writing_settings() {
    let temporary = tempdir().expect("settings tests need a temporary directory");
    let config_path = temporary.path().join("settings.json");
    let pictures = temporary.path().join("Pictures");

    let loaded = Settings::load_from(config_path.clone(), Some(pictures.clone()));

    assert!(
        loaded.error().is_none(),
        "a missing settings file is a normal first launch, not an error"
    );
    assert_eq!(
        loaded.settings().export_directory(),
        Some(pictures.as_path()),
        "a missing file should select the Pictures fallback"
    );
    assert!(
        !config_path.exists(),
        "loading must not write the resolved Pictures default to disk"
    );
}

#[test]
fn malformed_file_reports_an_error_and_keeps_the_pictures_fallback() {
    let temporary = tempdir().expect("settings tests need a temporary directory");
    let config_path = temporary.path().join("settings.json");
    let pictures = temporary.path().join("Pictures");
    fs::write(&config_path, b"{ this is not json")
        .expect("the malformed fixture should be writable");

    let loaded = Settings::load_from(config_path, Some(pictures.clone()));

    assert!(
        matches!(loaded.error(), Some(SettingsError::Parse { .. })),
        "a malformed file should report a parse error"
    );
    assert_eq!(
        loaded.settings().export_directory(),
        Some(pictures.as_path()),
        "a malformed file should keep the Pictures fallback"
    );
}

#[test]
fn unreadable_file_reports_an_error_and_keeps_the_pictures_fallback() {
    let temporary = tempdir().expect("settings tests need a temporary directory");
    let config_path = temporary.path().join("settings-directory");
    let pictures = temporary.path().join("Pictures");
    fs::create_dir(&config_path).expect("the directory fixture should be creatable");

    let loaded = Settings::load_from(config_path, Some(pictures.clone()));

    assert!(
        matches!(loaded.error(), Some(SettingsError::Read { .. })),
        "a settings path that is a directory should report a read error"
    );
    assert_eq!(
        loaded.settings().export_directory(),
        Some(pictures.as_path()),
        "an unreadable file should keep the Pictures fallback"
    );
}

#[test]
fn unwritable_settings_path_reports_an_error_and_keeps_the_resolved_default() {
    let temporary = tempdir().expect("settings tests need a temporary directory");
    let blocker = temporary.path().join("blocker");
    let config_path = blocker.join("settings.json");
    let pictures = temporary.path().join("Pictures");
    fs::write(&blocker, b"a regular file where a directory is required")
        .expect("the blocker fixture should be writable");

    let settings = Settings::load_from(config_path, Some(pictures.clone())).into_settings();
    let result = settings.save();

    assert!(
        matches!(result, Err(SettingsError::CreateDirectory { .. })),
        "an unwritable configuration path should report a directory error"
    );
    assert_eq!(
        settings.export_directory(),
        Some(pictures.as_path()),
        "a failed save must not discard the resolved default for the session"
    );
}
