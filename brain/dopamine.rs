use crate::constants::{
    DOPAMINE_MULTI, DOPAMINE_TAU_MS, MIN_REWARD_FRACTION, REWARD_EXPECT_LR, REWARD_EXPECT_TAU_MS,
    SIM_DT_MS,
};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

/// Lock-free f32 cell.
#[derive(Default)]
struct AtomicF(AtomicU32);

impl AtomicF {
    fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
    fn update(&self, f: impl Fn(f32) -> f32) -> f32 {
        let prev = self
            .0
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |b| {
                Some(f(f32::from_bits(b)).to_bits())
            })
            .unwrap_or(0);
        f(f32::from_bits(prev))
    }
}

/// Phasic dopamine signal. Rewards are discounted by an expected-reward estimate (a crude reward
/// prediction error), so predictable rewards stop pushing weights around. Cloneable handle.
#[derive(Clone)]
pub struct Dopamine {
    value: Arc<AtomicF>,
    expected: Arc<AtomicF>,
}

impl Dopamine {
    pub fn new() -> Self {
        Self {
            value: Arc::new(AtomicF::default()),
            expected: Arc::new(AtomicF::default()),
        }
    }

    /// Decays the signal quickly toward zero (and the reward expectation slowly), then returns it.
    pub fn step(&self) -> f32 {
        let decay = (-SIM_DT_MS / DOPAMINE_TAU_MS).exp();
        let exp_decay = (-SIM_DT_MS / REWARD_EXPECT_TAU_MS).exp();
        self.expected.update(|e| e * exp_decay);
        self.value.update(|v| {
            let v = v * decay;
            if v.abs() < 1e-3 { 0.0 } else { v }
        })
    }

    pub fn get(&self) -> f32 {
        self.value.get()
    }

    /// Manual reward (bypasses prediction error).
    pub fn up(&self) {
        self.value.update(|_| DOPAMINE_MULTI);
    }

    /// Punishment.
    pub fn down(&self) {
        self.value.update(|_| -DOPAMINE_MULTI);
    }

    /// Adds `delta`, clamped to +/- DOPAMINE_MULTI. Positive deltas are discounted by how much
    /// reward was already expected; negative deltas pass through unchanged.
    pub fn add(&self, delta: f32) {
        let eff = if delta > 0.0 {
            let expected = self.expected.get();
            self.expected
                .update(|e| e + REWARD_EXPECT_LR * (delta - e));
            (delta - expected).max(delta * MIN_REWARD_FRACTION)
        } else {
            delta
        };
        self.value
            .update(|v| (v + eff).clamp(-DOPAMINE_MULTI, DOPAMINE_MULTI));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn predicted_rewards_shrink() {
        let d = Dopamine::new();
        d.add(10.0);
        let first = d.get();
        for _ in 0..400 {
            d.step();
        }
        for _ in 0..5 {
            d.add(10.0);
            for _ in 0..400 {
                d.step();
            }
        }
        d.add(10.0);
        assert!(d.get() < first);
    }

    #[test]
    fn decays_fast() {
        let d = Dopamine::new();
        d.up();
        for _ in 0..1000 {
            d.step();
        }
        assert_eq!(d.get(), 0.0);
    }
}
