//! Loads and saves the single persisted setting: the export directory.
//!
//! The settings file is JSON with one field, `export_directory`, stored under
//! the platform configuration directory. Loading is tolerant: a missing or
//! malformed file leaves the Pictures directory selected without writing a new
//! file, so a first launch never creates configuration the user did not choose.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use directories::{ProjectDirs, UserDirs};
use serde::{Deserialize, Serialize};

const QUALIFIER: &str = "com";
const ORGANIZATION: &str = "Mistforge";
const APPLICATION: &str = "Mistforge";
const SETTINGS_FILE_NAME: &str = "settings.json";

/// The persisted settings file contents.
#[derive(Debug, Serialize, Deserialize)]
struct StoredSettings {
    export_directory: PathBuf,
}

/// The application settings, including the resolved export directory.
///
/// The export directory is resolved in memory on load and is not written back
/// until the caller saves after the user picks a folder. The configuration path
/// is retained so the same instance can save without re-resolving platform
/// directories.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    export_directory: Option<PathBuf>,
    config_path: Option<PathBuf>,
}

/// The outcome of loading settings, including an optional non-fatal error.
///
/// A missing file is not an error. Read, parse, and platform resolution
/// failures are reported here after the loader falls back to the Pictures
/// directory.
#[derive(Debug)]
pub struct SettingsLoad {
    settings: Settings,
    error: Option<SettingsError>,
}

impl SettingsLoad {
    /// Returns the loaded settings, whether or not a fallback was used.
    #[must_use]
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Returns the non-fatal error that caused a fallback, if any.
    #[must_use]
    pub fn error(&self) -> Option<&SettingsError> {
        self.error.as_ref()
    }

    /// Consumes the load result and returns the settings.
    #[must_use]
    pub fn into_settings(self) -> Settings {
        self.settings
    }
}

impl Settings {
    /// Loads settings from the platform configuration directory.
    ///
    /// When the file is absent or invalid, the export directory falls back to
    /// the platform Pictures directory. Nothing is written during loading.
    #[must_use]
    pub fn load() -> SettingsLoad {
        let config_path = ProjectDirs::from(QUALIFIER, ORGANIZATION, APPLICATION)
            .map(|directories| directories.config_dir().join(SETTINGS_FILE_NAME));
        let pictures_directory = UserDirs::new()
            .and_then(|directories| directories.picture_dir().map(Path::to_path_buf));

        match config_path {
            Some(path) => Self::load_from(path, pictures_directory),
            None => SettingsLoad {
                settings: Self {
                    export_directory: pictures_directory,
                    config_path: None,
                },
                error: Some(SettingsError::ConfigDirectoryUnavailable),
            },
        }
    }

    /// Loads settings from an explicit path with an explicit Pictures fallback.
    ///
    /// This constructor exists so tests and embedders can supply paths without
    /// touching the real configuration directory.
    #[must_use]
    pub fn load_from(config_path: PathBuf, pictures_directory: Option<PathBuf>) -> SettingsLoad {
        let mut export_directory = pictures_directory;
        let mut error = None;

        match fs::read(&config_path) {
            Ok(bytes) => match serde_json::from_slice::<StoredSettings>(&bytes) {
                Ok(stored) => export_directory = Some(stored.export_directory),
                Err(source) => {
                    error = Some(SettingsError::Parse {
                        path: config_path.clone(),
                        source,
                    });
                }
            },
            Err(source) if source.kind() == io::ErrorKind::NotFound => {}
            Err(source) => {
                error = Some(SettingsError::Read {
                    path: config_path.clone(),
                    source,
                });
            }
        }

        SettingsLoad {
            settings: Self {
                export_directory,
                config_path: Some(config_path),
            },
            error,
        }
    }

    /// Returns the configuration file path when one was resolved.
    #[must_use]
    pub fn config_path(&self) -> Option<&Path> {
        self.config_path.as_deref()
    }

    /// Returns the export directory in effect for this session.
    #[must_use]
    pub fn export_directory(&self) -> Option<&Path> {
        self.export_directory.as_deref()
    }

    /// Replaces the export directory without writing it to disk.
    pub fn set_export_directory(&mut self, directory: Option<PathBuf>) {
        self.export_directory = directory;
    }

    /// Writes the current export directory to the settings file.
    ///
    /// The in-memory value is unchanged when writing fails, so the session
    /// keeps the resolved default and can retry after the user changes it.
    ///
    /// # Errors
    ///
    /// Returns [`SettingsError::ConfigDirectoryUnavailable`] when no
    /// configuration path resolved, [`SettingsError::ExportDirectoryUnavailable`]
    /// when no export directory is selected, and a path or serialization error
    /// when the file cannot be written.
    pub fn save(&self) -> Result<(), SettingsError> {
        let path = self
            .config_path
            .as_deref()
            .ok_or(SettingsError::ConfigDirectoryUnavailable)?;
        let export_directory = self
            .export_directory
            .as_deref()
            .ok_or(SettingsError::ExportDirectoryUnavailable)?;

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|source| SettingsError::CreateDirectory {
                path: parent.to_path_buf(),
                source,
            })?;
        }

        let stored = StoredSettings {
            export_directory: export_directory.to_path_buf(),
        };
        let bytes = serde_json::to_vec_pretty(&stored)
            .map_err(|source| SettingsError::Serialize { source })?;
        fs::write(path, bytes).map_err(|source| SettingsError::Write {
            path: path.to_path_buf(),
            source,
        })
    }
}

/// Failures reported while resolving, reading, or writing settings.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SettingsError {
    /// The platform exposes no configuration directory.
    #[error("no platform configuration directory is available")]
    ConfigDirectoryUnavailable,
    /// No export directory is selected, so there is nothing to persist.
    #[error("no export directory is available")]
    ExportDirectoryUnavailable,
    /// The settings file could not be read.
    #[error("failed to read settings from {path}")]
    Read {
        /// The settings file that could not be read.
        path: PathBuf,
        /// The underlying I/O failure.
        #[source]
        source: io::Error,
    },
    /// The settings file contains malformed JSON.
    #[error("failed to parse settings from {path}")]
    Parse {
        /// The settings file that could not be parsed.
        path: PathBuf,
        /// The underlying JSON failure.
        #[source]
        source: serde_json::Error,
    },
    /// The configuration directory could not be created.
    #[error("failed to create the settings directory {path}")]
    CreateDirectory {
        /// The directory that could not be created.
        path: PathBuf,
        /// The underlying I/O failure.
        #[source]
        source: io::Error,
    },
    /// The settings file could not be written.
    #[error("failed to write settings to {path}")]
    Write {
        /// The settings file that could not be written.
        path: PathBuf,
        /// The underlying I/O failure.
        #[source]
        source: io::Error,
    },
    /// The settings could not be serialized to JSON.
    #[error("failed to serialize settings")]
    Serialize {
        /// The underlying JSON failure.
        #[source]
        source: serde_json::Error,
    },
}

#[cfg(test)]
mod tests;
