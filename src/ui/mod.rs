//! Desktop user interface.

pub mod algorithm_browser;
pub mod export_panel;
pub mod parameter_editor;
pub mod preview_upload;
pub mod shell;
pub mod theme;
pub mod variation_grid;

pub use export_panel::{ExportPanel, ExportPanelEvent};
pub use shell::Shell;
