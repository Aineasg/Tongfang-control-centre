use super::*;

fn mapped_count() -> usize {
    app_config::keyboard::zone_to_rc().len()
}

#[test]
fn every_animation_emits_only_mapped_cells_in_range() {
    let valid: Vec<(u8, u8)> = app_config::keyboard::zone_to_rc().values().copied().collect();
    for kind in Animation::ALL {
        let mut state = AnimationState::new(kind, (50, 20, 0));
        for _ in 0..50 {
            let frame = state.tick(5);
            assert_eq!(frame.len(), mapped_count(), "{kind:?} emitted the wrong cell count");
            for rc in frame.keys() {
                assert!(valid.contains(rc), "{kind:?} lit unmapped cell {rc:?}");
            }
        }
    }
}

#[test]
fn fire_burns_hotter_at_the_bottom() {
    let mut state = AnimationState::new(Animation::Fire, (0, 0, 0));
    // Let the flame establish itself before sampling.
    for _ in 0..60 {
        state.tick(5);
    }
    let frame = state.tick(5);

    let row_brightness = |want: u8| -> u32 {
        frame
            .iter()
            .filter(|((row, _), _)| *row == want)
            .map(|(_, (r, g, b))| *r as u32 + *g as u32 + *b as u32)
            .sum()
    };
    // Row 0 is the space-bar row and the fuel source; row 5 is the
    // function row. Fire rises, so the bottom must stay hotter.
    assert!(
        row_brightness(0) > row_brightness(5),
        "fire is upside down: bottom={} top={}",
        row_brightness(0),
        row_brightness(5)
    );
}

#[test]
fn fire_actually_reaches_the_top_row() {
    // The failure this guards: cooling tuned for Doom's 100+ row buffer
    // burns out after two rows on a 6-row grid, and the top half of the
    // keyboard just stays dark.
    let mut state = AnimationState::new(Animation::Fire, (0, 0, 0));
    let mut top_lit = 0;
    for _ in 0..200 {
        let frame = state.tick(5);
        top_lit += frame
            .iter()
            .filter(|((row, _), (r, g, b))| *row == 5 && (*r > 0 || *g > 0 || *b > 0))
            .count();
    }
    assert!(top_lit > 0, "flame never reached row 5 in 200 frames");
}

#[test]
fn breathe_uses_the_chosen_colour_and_never_fully_blacks_out() {
    let mut state = AnimationState::new(Animation::Breathe, (50, 0, 50));
    let mut saw_lit = false;
    for _ in 0..400 {
        let frame = state.tick(5);
        let (r, g, b) = *frame.values().next().unwrap();
        // Purple in, purple out — green is never introduced.
        assert_eq!(g, 0, "breathe invented a green channel");
        assert_eq!(r, b, "breathe skewed the chosen hue");
        if r > 0 {
            saw_lit = true;
        }
    }
    assert!(saw_lit, "breathe never lit up");
}

#[test]
fn speed_changes_the_step_not_the_frame_rate() {
    for kind in Animation::ALL {
        assert!(kind.pace(1) < kind.pace(5) && kind.pace(5) < kind.pace(10), "{kind:?}");
        // Out-of-range input clamps.
        assert_eq!(kind.pace(0), kind.pace(1));
        assert_eq!(kind.pace(200), kind.pace(10));
    }
}

#[test]
fn frames_use_the_keyboards_full_colour_range() {
    let mut state = AnimationState::new(Animation::Breathe, (50, 0, 0));
    let mut brightest = 0;
    for _ in 0..400 {
        brightest = brightest.max(state.tick(5).values().next().unwrap().0);
    }
    assert!(brightest >= 250, "brightest was {brightest}");
}

#[test]
fn a_slow_fade_moves_in_small_steps() {
    let mut state = AnimationState::new(Animation::Breathe, (50, 0, 0));
    let mut previous = state.tick(1).values().next().unwrap().0;
    for _ in 0..600 {
        let next = state.tick(1).values().next().unwrap().0;
        assert!(next.abs_diff(previous) <= 4, "{previous} -> {next}");
        previous = next;
    }
}

#[test]
fn slow_fire_still_moves_every_frame() {
    let mut state = AnimationState::new(Animation::Fire, (0, 0, 0));
    for _ in 0..30 {
        state.tick(1);
    }
    let mut previous = state.tick(1);
    for _ in 0..30 {
        let next = state.tick(1);
        assert_ne!(next, previous);
        previous = next;
    }
}

#[test]
fn a_thousand_ticks_never_panic() {
    for kind in Animation::ALL {
        let mut state = AnimationState::new(kind, (50, 50, 50));
        for _ in 0..1000 {
            state.tick(5);
        }
    }
}
