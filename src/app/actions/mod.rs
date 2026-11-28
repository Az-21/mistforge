//! Keyboard shortcut resolution with explicit focus gates.
//!
//! The shell asks this module before acting, so text fields keep their keystrokes and single-letter shortcuts never fire while the seed field is focused.
//! `FocusSearch` is a GPUI action so the application can bind `Ctrl+F` and `Cmd+F` from any focus target.

/// Focuses the algorithm search field from any focus target.
#[expect(
    clippy::exhaustive_structs,
    reason = "GPUI actions are unit structs constructed at key binding sites"
)]
#[derive(Clone, PartialEq, Eq, Default, Debug, gpui_kit::Action)]
#[action(namespace = mistforge)]
pub struct FocusSearch;

/// The control that currently owns keyboard focus.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusTarget {
    /// The editable base seed field.
    SeedField,
    /// The variation grid.
    VariationGrid,
    /// The algorithm list.
    AlgorithmList,
    /// Any text or numeric parameter control.
    ParameterEditor,
    /// A resolution or export field.
    ExportPanel,
    /// Focus sits somewhere else or nowhere.
    Other,
}

/// A keyboard shortcut the shell can execute.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    /// Draw a new base seed.
    Reroll,
    /// Export the selected variation.
    Export,
    /// Focus the algorithm search field.
    FocusSearch,
}

/// A keyboard event reduced to the parts shortcut resolution needs.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutKey {
    /// A character key with no primary modifier.
    Character(char),
    /// The Enter key.
    Enter,
    /// The primary search shortcut, either Ctrl+F or Cmd+F.
    FindShortcut,
}

/// Resolves a key press against the focused control.
#[must_use]
pub fn resolve_shortcut(focus: FocusTarget, key: ShortcutKey) -> Option<Shortcut> {
    match key {
        ShortcutKey::FindShortcut => Some(Shortcut::FocusSearch),
        ShortcutKey::Character('r' | 'R') if focus == FocusTarget::VariationGrid => {
            Some(Shortcut::Reroll)
        }
        ShortcutKey::Enter if focus == FocusTarget::VariationGrid => Some(Shortcut::Export),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
