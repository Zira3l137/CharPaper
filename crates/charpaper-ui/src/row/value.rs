// Steps through a row's values.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Step {
    pub change: Change,
    // From the wheel or a held arrow rather than a single click.
    pub continuous: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Change {
    // Places to move, forward when positive.
    By(i32),
    // A choice picked straight from a list, by its place in it.
    To(usize),
}

impl Step {
    // A click goes round from the last value to the first; spinning the wheel stops at the end
    // instead of landing back where it started.
    pub(crate) fn wraps(&self) -> bool {
        !self.continuous
    }

    // How far a number moves. A number is never picked from a list, so a pick moves it nowhere.
    pub(crate) fn by(&self) -> i32 {
        match self.change {
            Change::By(by) => by,
            Change::To(_) => 0,
        }
    }
}

// max and min rather than clamp: they turn a NaN, say from the log of a zero, into 0.
#[allow(clippy::manual_clamp)]
pub(super) fn fraction(value: f32, min: f32, max: f32) -> f32 {
    if max > min { ((value - min) / (max - min)).max(0.0).min(1.0) } else { 0.0 }
}

// The option the step lands on. Moving by places goes round past either end when the step
// wraps and stops there otherwise. An unknown current value moves to the first option.
pub(crate) fn stepped<T: PartialEq + Clone>(options: &[T], current: &T, step: &Step) -> Option<T> {
    let len = options.len() as i32;
    let index = match (step.change, options.iter().position(|o| o == current)) {
        (Change::To(index), _) => index as i32,
        (Change::By(by), Some(i)) if step.wraps() => (i as i32 + by).rem_euclid(len),
        (Change::By(by), Some(i)) => (i as i32 + by).clamp(0, len - 1),
        (Change::By(_), None) => 0,
    };
    options.get(index as usize).cloned()
}

pub(crate) fn pick<T: PartialEq + Clone>(options: &[T], value: &mut T, step: &Step) {
    if let Some(next) = stepped(options, value, step) {
        *value = next;
    }
}

// A switch is a list of Off and On: a click flips it, going up turns it on, going down off.
pub(crate) fn flip(on: &mut bool, step: &Step) {
    *on = flipped(*on, step);
}

pub(crate) fn flipped(on: bool, step: &Step) -> bool {
    stepped(&[false, true], &on, step).unwrap_or(on)
}

// How a number moves: `step` a place, between `min` and `max`, rounded to `1 / per_unit` so
// that repeated steps don't drift into values like 0.15000001.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Scale {
    pub step: f32,
    pub min: f32,
    pub max: f32,
    pub per_unit: f32,
}

impl Scale {
    pub(crate) fn nudge(self, value: f32, step: &Step) -> f32 {
        let next = (value + step.by() as f32 * self.step).clamp(self.min, self.max);
        (next * self.per_unit).round() / self.per_unit
    }
}

// A value between stops, like one typed into suite.toml, moves to the next stop. Stops at the
// ends rather than going round.
pub(crate) fn step_stops(stops: &[f32], current: f32, by: i32) -> f32 {
    (0..by.unsigned_abs()).fold(current, |value, _| {
        let next = if by > 0 {
            stops.iter().copied().find(|&s| s > value * 1.001)
        } else {
            stops.iter().rev().copied().find(|&s| s < value * 0.999)
        };
        next.unwrap_or(value)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fraction_stays_within_the_track() {
        assert_eq!(fraction(f32::NAN, 0.0, 2.0), 0.0);
        assert_eq!(fraction(-2.0, 0.0, 2.0), 0.0);
        assert_eq!(fraction(1.0, 0.0, 2.0), 0.5);
        assert_eq!(fraction(3.0, 0.0, 2.0), 1.0);
        assert_eq!(fraction(0.5, 1.0, 1.0), 0.0);
    }

    #[test]
    fn clicks_wrap_and_continuous_input_stops_at_the_end() {
        let click = Step { change: Change::By(1), continuous: false };
        let wheel = Step { continuous: true, ..click };
        let choice = Step { change: Change::To(1), ..click };
        assert_eq!(stepped(&[0, 1, 2], &2, &click), Some(0));
        assert_eq!(stepped(&[0, 1, 2], &2, &wheel), Some(2));
        assert_eq!(stepped(&[0, 1, 2], &9, &choice), Some(1));
        assert_eq!(stepped(&[0, 1, 2], &9, &click), Some(0));
        assert_eq!(stepped(&[], &0, &click), None);
        assert_eq!(choice.by(), 0);
    }

    #[test]
    fn numeric_steps_round_and_clamp() {
        let scale = Scale { step: 0.05, min: 0.0, max: 1.0, per_unit: 100.0 };
        let step = Step { change: Change::By(2), continuous: true };
        assert_eq!(scale.nudge(0.1, &step), 0.2);
        assert_eq!(scale.nudge(0.95, &step), 1.0);
    }

    #[test]
    fn discrete_stops_accept_values_between_steps() {
        let stops = [0.5, 1.0, 1.5, 2.0];
        assert_eq!(step_stops(&stops, 0.75, 1), 1.0);
        assert_eq!(step_stops(&stops, 0.75, -1), 0.5);
        assert_eq!(step_stops(&stops, 0.75, 4), 2.0);
        assert_eq!(step_stops(&stops, 1.0, 0), 1.0);
    }
}
