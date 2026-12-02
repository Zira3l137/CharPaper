// A rectangle in physical pixels by its edges, as Windows' RECT: left and top inside it, right
// and bottom just past it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edges {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

// More pieces than this left showing means windows scattered all over, which don't cover
// anything whole. Counted as showing: a paused wallpaper that can be seen looks broken.
const MOST_PIECES: usize = 256;

// Whether `windows` together leave none of `area` showing, as two windows snapped side by side
// do, or a pile of them.
pub fn covered(area: Edges, windows: &[Edges]) -> bool {
    let mut showing = vec![area];
    for window in windows {
        showing = showing.into_iter().flat_map(|piece| piece.minus(window)).collect();
        if showing.is_empty() {
            return true;
        }
        if showing.len() > MOST_PIECES {
            return false;
        }
    }
    false
}

impl Edges {
    fn is_empty(&self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    // What `cut` leaves of this, in up to four pieces: the bands above and below it, and the
    // parts left and right of it between them.
    fn minus(self, cut: &Edges) -> Vec<Edges> {
        let overlap = Edges {
            left: self.left.max(cut.left),
            top: self.top.max(cut.top),
            right: self.right.min(cut.right),
            bottom: self.bottom.min(cut.bottom),
        };
        if overlap.is_empty() {
            return vec![self];
        }
        let pieces = [
            Edges { bottom: overlap.top, ..self },
            Edges { top: overlap.bottom, ..self },
            Edges { top: overlap.top, bottom: overlap.bottom, right: overlap.left, ..self },
            Edges { top: overlap.top, bottom: overlap.bottom, left: overlap.right, ..self },
        ];
        pieces.into_iter().filter(|piece| !piece.is_empty()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Edges = Edges { left: 0, top: 0, right: 1920, bottom: 1040 };

    fn edges(left: i32, top: i32, right: i32, bottom: i32) -> Edges {
        Edges { left, top, right, bottom }
    }

    #[test]
    fn a_maximized_window_covers() {
        assert!(covered(SCREEN, &[edges(-8, -8, 1928, 1048)]));
    }

    #[test]
    fn two_snapped_halves_cover() {
        assert!(covered(SCREEN, &[edges(0, 0, 960, 1040), edges(960, 0, 1920, 1040)]));
    }

    #[test]
    fn four_overlapping_quarters_cover() {
        let quarters = [
            edges(0, 0, 1000, 600),
            edges(900, 0, 1920, 600),
            edges(0, 500, 1000, 1040),
            edges(900, 500, 1920, 1040),
        ];
        assert!(covered(SCREEN, &quarters));
    }

    #[test]
    fn a_gap_of_one_pixel_shows() {
        assert!(!covered(SCREEN, &[edges(0, 0, 960, 1040), edges(961, 0, 1920, 1040)]));
    }

    #[test]
    fn windows_elsewhere_cover_nothing() {
        assert!(!covered(SCREEN, &[edges(1920, 0, 3840, 1080), edges(-1920, 0, 0, 1080)]));
        assert!(!covered(SCREEN, &[]));
    }

    #[test]
    fn snapped_windows_on_a_monitor_left_of_the_primary_only_cover_that_monitor() {
        let secondary = edges(-1920, -160, 0, 880);
        let left = edges(-1920, -160, -960, 880);
        let right = edges(-960, -160, 8, 880);
        assert!(covered(secondary, &[left, right]));
        assert!(!covered(SCREEN, &[left, right]));
        assert!(!covered(secondary, &[right]));
    }

    #[test]
    fn a_window_in_the_middle_leaves_a_frame() {
        assert!(!covered(SCREEN, &[edges(10, 10, 1910, 1030)]));
    }

    #[test]
    fn scattered_windows_stop_the_count() {
        let tiny: Vec<Edges> =
            (0..2000).map(|i| edges(i % 1900, i % 1000, i % 1900 + 3, i % 1000 + 3)).collect();
        assert!(!covered(SCREEN, &tiny));
    }
}
