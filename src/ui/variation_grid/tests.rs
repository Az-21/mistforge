//! Grid model, caption, and tile state tests.

use super::{GridModel, TileState};
use crate::algorithms::hash;
use crate::app::app_state::VARIATION_COUNT;

#[test]
fn the_grid_starts_with_nine_placeholders() {
    let grid = GridModel::new(7);

    assert_eq!(grid.base_seed(), 7);
    assert_eq!(grid.selected(), None);
    for index in 0..VARIATION_COUNT {
        assert_eq!(grid.tile_state(index), Some(&TileState::Placeholder));
    }
    assert_eq!(grid.tile_state(VARIATION_COUNT), None);
}

#[test]
fn captions_use_one_based_numbers_and_derived_seeds() {
    let grid = GridModel::new(42);

    for index in 0..VARIATION_COUNT {
        let caption = grid
            .caption(index)
            .expect("every tile should have a caption");
        let seed = hash::variation_seed(42, u32::try_from(index).expect("small index"));
        assert_eq!(caption, format!("Tile {} - seed {seed}", index + 1));
    }
    assert_eq!(grid.caption(VARIATION_COUNT), None);
}

#[test]
fn selecting_a_tile_keeps_the_index_and_rejects_out_of_grid_values() {
    let mut grid = GridModel::new(9);

    assert!(grid.select(4));
    assert_eq!(grid.selected(), Some(4));
    assert!(!grid.select(VARIATION_COUNT));
    assert_eq!(grid.selected(), Some(4));

    grid.clear_selection();
    assert_eq!(grid.selected(), None);
}

#[test]
fn starting_a_generation_replaces_every_tile_state() {
    let mut grid = GridModel::new(3);
    assert!(grid.complete(0));
    assert!(grid.fail(1, "render failed"));

    assert_eq!(grid.tile_state(0), Some(&TileState::Ready));
    assert_eq!(
        grid.tile_state(1),
        Some(&TileState::Failed("render failed".to_owned()))
    );

    grid.begin_generation();

    for index in 0..VARIATION_COUNT {
        assert_eq!(
            grid.tile_state(index),
            Some(&TileState::Loading),
            "a new generation should show loading placeholders instead of stale images"
        );
    }
}

#[test]
fn a_new_base_seed_resets_the_grid() {
    let mut grid = GridModel::new(3);
    assert!(grid.complete(0));

    grid.set_base_seed(4);

    assert_eq!(grid.base_seed(), 4);
    assert_eq!(grid.tile_state(0), Some(&TileState::Placeholder));
    assert_ne!(grid.derived_seed(0), Some(hash::variation_seed(3, 0)));
}
