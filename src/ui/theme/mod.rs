//! Color tokens and spacing constants shared by the Mistforge shell.

use gpui_kit::{Hsla, Pixels, hsla, px};

/// The window backdrop behind the three shell columns.
pub const APP_BACKGROUND: Hsla = hsla(0.61, 0.18, 0.06, 1.0);
/// The header, side columns, and status bar surface.
pub const PANEL_BACKGROUND: Hsla = hsla(0.61, 0.16, 0.09, 1.0);
/// The flexible preview column surface.
pub const PREVIEW_BACKGROUND: Hsla = hsla(0.61, 0.20, 0.04, 1.0);
/// Separators between shell regions.
pub const BORDER: Hsla = hsla(0.61, 0.12, 0.18, 1.0);
/// Primary readable text.
pub const TEXT_PRIMARY: Hsla = hsla(0.60, 0.08, 0.94, 1.0);
/// Secondary and placeholder text.
pub const TEXT_MUTED: Hsla = hsla(0.60, 0.06, 0.62, 1.0);
/// Selection and focus accent.
pub const ACCENT: Hsla = hsla(0.55, 0.85, 0.60, 1.0);
/// Error and destructive action color.
pub const DANGER: Hsla = hsla(0.0, 0.72, 0.58, 1.0);

/// The smallest gap between related controls.
pub const SPACING_XXS: Pixels = px(2.0);
/// The gap between tightly related controls.
pub const SPACING_XS: Pixels = px(4.0);
/// The gap between controls in one group.
pub const SPACING_SM: Pixels = px(8.0);
/// The gap between groups inside a region.
pub const SPACING_MD: Pixels = px(12.0);
/// The padding of a shell region.
pub const SPACING_LG: Pixels = px(16.0);
/// The gap between major shell regions.
pub const SPACING_XL: Pixels = px(24.0);

/// The narrowest allowed side column.
pub const SIDE_COLUMN_MIN_WIDTH: Pixels = px(240.0);
/// The widest allowed side column.
pub const SIDE_COLUMN_MAX_WIDTH: Pixels = px(320.0);
/// The default side column width.
pub const SIDE_COLUMN_WIDTH: Pixels = px(280.0);
/// The height of the header region.
pub const HEADER_HEIGHT: Pixels = px(52.0);
/// The height of the status bar region.
pub const STATUS_BAR_HEIGHT: Pixels = px(28.0);

#[cfg(test)]
mod tests;
