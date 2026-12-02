use std::sync::Arc;
use std::sync::atomic::AtomicU32;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use rodio::Source;

// Rodio's own player controls use the same period.
const TICK: Duration = Duration::from_millis(5);

// A level from silent (0) to full (1), shared by the app and the audio thread. The app sets
// where it should go and how fast; the audio thread moves it there a step every tick. Fades
// stay smooth that way even while the app wakes only once a second.
#[derive(Clone)]
pub(crate) struct Envelope(Arc<Levels>);

// f32 bits, since there is no atomic float.
struct Levels {
    now: AtomicU32,
    target: AtomicU32,
    per_second: AtomicU32,
}

impl Envelope {
    pub fn new(level: f32) -> Self {
        Self(Arc::new(Levels {
            now: AtomicU32::new(level.to_bits()),
            target: AtomicU32::new(level.to_bits()),
            per_second: AtomicU32::new(f32::INFINITY.to_bits()),
        }))
    }

    pub fn fading_in(over: Duration) -> Self {
        let envelope = Self::new(if over.is_zero() { 1.0 } else { 0.0 });
        envelope.fade_to(1.0, over);
        envelope
    }

    // `over` is how long a fade across the whole range takes.
    pub fn fade_to(&self, target: f32, over: Duration) {
        let per_second = if over.is_zero() { f32::INFINITY } else { over.as_secs_f32().recip() };
        self.0.per_second.store(per_second.to_bits(), Relaxed);
        self.0.target.store(target.to_bits(), Relaxed);
    }

    pub fn level(&self) -> f32 {
        f32::from_bits(self.0.now.load(Relaxed))
    }

    pub fn apply<S>(&self, source: S) -> impl Source + Send + 'static
    where
        S: Source + Send + 'static,
    {
        let envelope = self.clone();
        source
            .amplify(gain(self.level()))
            .periodic_access(TICK, move |amplified| amplified.set_factor(envelope.step()))
    }

    // Under a second envelope too, such as the one a whole group of sounds fades by. Each
    // envelope is stepped by one source only, so a shared level would move too fast; a group's
    // level is copied into an envelope of each sound's own.
    pub fn apply_under<S>(&self, group: &Envelope, source: S) -> impl Source + Send + 'static
    where
        S: Source + Send + 'static,
    {
        let (own, group) = (self.clone(), group.clone());
        source
            .amplify(gain(own.level()) * gain(group.level()))
            .periodic_access(TICK, move |amplified| amplified.set_factor(own.step() * group.step()))
    }

    fn step(&self) -> f32 {
        let now = self.level();
        let target = f32::from_bits(self.0.target.load(Relaxed));
        let step = f32::from_bits(self.0.per_second.load(Relaxed)) * TICK.as_secs_f32();
        let next = if now < target { (now + step).min(target) } else { (now - step).max(target) };
        self.0.now.store(next.to_bits(), Relaxed);
        gain(next)
    }
}

impl Default for Envelope {
    fn default() -> Self {
        Self::new(0.0)
    }
}

// Squared, so a fade sounds even. Ears hear loudness on a curve: a straight line stays loud
// most of the way and then drops off all at once.
fn gain(level: f32) -> f32 {
    level * level
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;
    use std::num::NonZeroU32;

    use rodio::buffer::SamplesBuffer;

    use super::*;

    #[test]
    fn a_fade_advances_each_tick_and_stops_at_the_target() {
        let envelope = Envelope::fading_in(4 * TICK);
        assert_eq!(envelope.level(), 0.0);
        for level in [0.25, 0.5, 0.75, 1.0, 1.0] {
            assert!((envelope.step() - level * level).abs() < 1e-6);
        }

        envelope.fade_to(0.6, 4 * TICK);
        assert!((envelope.step() - 0.75 * 0.75).abs() < 1e-6);
        assert!((envelope.step() - 0.6 * 0.6).abs() < 1e-6);
        assert_eq!(envelope.level(), 0.6);
    }

    #[test]
    fn a_zero_duration_change_reaches_its_target_in_one_tick() {
        let envelope = Envelope::fading_in(Duration::ZERO);
        assert_eq!(envelope.level(), 1.0);
        envelope.clone().fade_to(0.5, Duration::ZERO);
        assert_eq!(envelope.step(), 0.25);
        assert_eq!(envelope.level(), 0.5);
    }

    #[test]
    fn a_voice_under_a_group_multiplies_the_two_gains() {
        let sample = || SamplesBuffer::new(NonZeroU16::MIN, NonZeroU32::MIN, [1.0]);
        let voice = Envelope::new(0.5);
        let group = Envelope::new(0.5);
        assert_eq!(voice.apply(sample()).next(), Some(0.25));
        assert_eq!(voice.apply_under(&group, sample()).next(), Some(0.0625));
    }
}
