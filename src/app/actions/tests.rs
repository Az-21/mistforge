//! Focus-gated shortcut and seed-field isolation tests.

use super::{FocusTarget, Shortcut, ShortcutKey, resolve_shortcut};

#[test]
fn grid_focus_enables_reroll_and_export() {
    assert_eq!(
        resolve_shortcut(FocusTarget::VariationGrid, ShortcutKey::Character('r')),
        Some(Shortcut::Reroll)
    );
    assert_eq!(
        resolve_shortcut(FocusTarget::VariationGrid, ShortcutKey::Character('R')),
        Some(Shortcut::Reroll)
    );
    assert_eq!(
        resolve_shortcut(FocusTarget::VariationGrid, ShortcutKey::Enter),
        Some(Shortcut::Export)
    );
}

#[test]
fn the_seed_field_owns_its_keystrokes() {
    for key in [
        ShortcutKey::Character('r'),
        ShortcutKey::Character('R'),
        ShortcutKey::Enter,
        ShortcutKey::Character('1'),
    ] {
        assert_eq!(
            resolve_shortcut(FocusTarget::SeedField, key),
            None,
            "typing in the seed field must never reroll or export"
        );
    }
}

#[test]
fn single_letter_shortcuts_stay_out_of_other_panels() {
    for focus in [
        FocusTarget::AlgorithmList,
        FocusTarget::ParameterEditor,
        FocusTarget::ExportPanel,
        FocusTarget::Other,
    ] {
        assert_eq!(resolve_shortcut(focus, ShortcutKey::Character('r')), None);
        assert_eq!(resolve_shortcut(focus, ShortcutKey::Enter), None);
    }
}

#[test]
fn the_search_shortcut_works_from_any_focus() {
    for focus in [
        FocusTarget::SeedField,
        FocusTarget::VariationGrid,
        FocusTarget::AlgorithmList,
        FocusTarget::ParameterEditor,
        FocusTarget::ExportPanel,
        FocusTarget::Other,
    ] {
        assert_eq!(
            resolve_shortcut(focus, ShortcutKey::FindShortcut),
            Some(Shortcut::FocusSearch)
        );
    }
}
