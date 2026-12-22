//! Keeps a curve or a set of limits valid while it is being dragged, so the
//! EC layer never has to refuse what the editor produced.

/// Full speed, in percent.
const FULL_DUTY: u8 = 100;

/// Sets one point; cooler points may not be faster, hotter ones not slower.
/// The last point never goes below `minimum_hottest`.
pub(crate) fn set_duty(duties: &mut [u8], step: usize, percent: u8, minimum_hottest: u8) {
    if step >= duties.len() {
        return;
    }
    let mut percent = percent.min(FULL_DUTY);
    if step == duties.len() - 1 {
        percent = percent.max(minimum_hottest);
    }
    duties[step] = percent;
    for (other, duty) in duties.iter_mut().enumerate() {
        if other < step {
            *duty = (*duty).min(percent);
        } else if other > step {
            *duty = (*duty).max(percent);
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Limit {
    Pl1,
    Pl2,
    Pl4,
}

/// The EC layer requires PL1 <= PL2 <= PL4. The one just moved wins.
pub(crate) fn order_limits(limits: (u8, u8, u8), moved: Limit) -> (u8, u8, u8) {
    let (mut pl1, mut pl2, mut pl4) = limits;
    match moved {
        Limit::Pl1 => {
            pl2 = pl2.max(pl1);
            pl4 = pl4.max(pl2);
        }
        Limit::Pl2 => {
            pl1 = pl1.min(pl2);
            pl4 = pl4.max(pl2);
        }
        Limit::Pl4 => {
            pl2 = pl2.min(pl4);
            pl1 = pl1.min(pl2);
        }
    }
    (pl1, pl2, pl4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raising_a_point_lifts_the_hotter_ones() {
        let mut duties = [0, 30, 35, 40, 50, 60];
        set_duty(&mut duties, 1, 45, 50);
        assert_eq!(duties, [0, 45, 45, 45, 50, 60]);
    }

    #[test]
    fn lowering_a_point_lowers_the_cooler_ones() {
        let mut duties = [20, 30, 35, 40, 50, 60];
        set_duty(&mut duties, 3, 25, 50);
        assert_eq!(duties, [20, 25, 25, 25, 50, 60]);
    }

    #[test]
    fn the_hottest_point_keeps_its_minimum() {
        let mut duties = [0, 30, 60];
        set_duty(&mut duties, 2, 10, 50);
        assert_eq!(duties, [0, 30, 50]);
    }

    #[test]
    fn a_point_never_exceeds_full_speed_or_an_unknown_step() {
        let mut duties = [0, 30, 60];
        set_duty(&mut duties, 1, 200, 50);
        assert_eq!(duties, [0, 100, 100]);
        set_duty(&mut duties, 9, 10, 50);
        assert_eq!(duties, [0, 100, 100]);
    }

    #[test]
    fn the_changed_power_limit_pushes_the_others() {
        assert_eq!(order_limits((100, 85, 100), Limit::Pl1), (100, 100, 100));
        assert_eq!(order_limits((75, 60, 100), Limit::Pl2), (60, 60, 100));
        assert_eq!(order_limits((75, 85, 55), Limit::Pl4), (55, 55, 55));
        assert_eq!(order_limits((75, 120, 100), Limit::Pl2), (75, 120, 120));
    }
}
