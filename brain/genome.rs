// A genome describes the *starting* brain: wiring, neuron types/parameters and learning-rule
// hyperparameters. It never contains transient state (membrane potential, traces, eligibility,
// candidate correlations), so evolving genomes is Baldwinian by default: evolution selects for
// brains that learn well. `Simulation::get_genome` returns current (learned) weights if a
// Lamarckian variant is wanted.
use super::rng::Rng;
use crate::constants::*;
use std::fmt::Write as _;

/// Learning-rule / noise hyperparameters that evolution may tune.
#[derive(Clone, Debug, PartialEq)]
pub struct Hyper {
    pub dopamine_lr: f32,
    pub promote_threshold: f32,
    pub prune_weight: f32,
    pub grow_prob: f32,
    pub noise_amp: f32,
    pub target_rate: f32,
    pub cand_ltp: f32,
}

impl Default for Hyper {
    fn default() -> Self {
        Self {
            dopamine_lr: DOPAMINE_LEARNING_RATE,
            promote_threshold: PROMOTE_THRESHOLD,
            prune_weight: PRUNE_WEIGHT,
            grow_prob: GROW_PROB,
            noise_amp: NOISE_AMPLITUDE,
            target_rate: TARGET_FIRING_PROB,
            cand_ltp: CAND_LTP,
        }
    }
}

impl Hyper {
    fn fields(&mut self) -> [(&mut f32, f32, f32); 7] {
        [
            (&mut self.dopamine_lr, 0.00005, 0.005),
            (&mut self.promote_threshold, 0.2, 0.95),
            (&mut self.prune_weight, 0.0, 0.3),
            (&mut self.grow_prob, 0.0, 0.5),
            (&mut self.noise_amp, 0.0, 1.0),
            (&mut self.target_rate, 0.002, 0.1),
            (&mut self.cand_ltp, 0.01, 0.4),
        ]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NeuronGene {
    pub inhibitory: bool,
    pub threshold: f32,
    /// Membrane time constant in ms.
    pub tau_ms: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SynapseGene {
    pub pre: u32,
    pub post: u32,
    pub weight: f32,
    /// Delay in ticks (>= 1).
    pub delay: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Genome {
    pub hyper: Hyper,
    pub neurons: Vec<NeuronGene>,
    pub synapses: Vec<SynapseGene>,
}

pub fn max_delay_ticks() -> u8 {
    ((MAX_DELAY_MS / SIM_DT_MS).round() as u8).clamp(1, 15)
}

impl Genome {
    /// Random sparse recurrent wiring: every non-input neuron gets `STARTING_DENDRITE_COUNT` inputs
    /// drawn from all other neurons.
    pub fn random(seed: u64) -> Self {
        let mut rng = Rng::new(seed ^ 0xA5A5_5A5A);
        let first_out = TOTAL_NEURONS - OUTPUT_NEURONS;
        let neurons: Vec<NeuronGene> = (0..TOTAL_NEURONS)
            .map(|i| NeuronGene {
                inhibitory: i >= INPUT_NEURONS && i < first_out && rng.chance(INHIBITORY_FRACTION),
                threshold: TRIGGER_THRESHOLD,
                tau_ms: MEMBRANE_TAU_MS,
            })
            .collect();

        let input_bias = (INPUT_WIRING_SHARE - INPUT_NEURONS as f32 / TOTAL_NEURONS as f32).max(0.0);
        let mut synapses = Vec::new();
        let mut out_count = vec![0usize; TOTAL_NEURONS];
        for post in INPUT_NEURONS..TOTAL_NEURONS {
            let mut chosen: Vec<u32> = Vec::with_capacity(STARTING_DENDRITE_COUNT);
            let mut guard = 0;
            while chosen.len() < STARTING_DENDRITE_COUNT && guard < 1000 {
                guard += 1;
                // In big nets uniform wiring would leave neurons almost deaf to the inputs, so
                // bias some picks toward input neurons until they are ~INPUT_WIRING_SHARE of all.
                let pre = if rng.chance(input_bias) {
                    rng.below(INPUT_NEURONS)
                } else {
                    rng.below(TOTAL_NEURONS)
                };
                if pre == post || chosen.contains(&(pre as u32)) || out_count[pre] >= OUT_CAP {
                    continue;
                }
                chosen.push(pre as u32);
                out_count[pre] += 1;
                let gain = if neurons[pre].inhibitory { INHIBITORY_GAIN } else { 1.0 };
                synapses.push(SynapseGene {
                    pre: pre as u32,
                    post: post as u32,
                    weight: DENDRITE_GEN_STRENGTH * gain,
                    delay: 1 + rng.below(max_delay_ticks() as usize) as u8,
                });
            }
        }
        Self { hyper: Hyper::default(), neurons, synapses }
    }

    // ---- Variation operators ----

    /// Gaussian weight noise on a fraction of synapses, structural changes, parameter jitter.
    pub fn mutate(&mut self, rng: &mut Rng, m: &MutationRates) {
        for s in &mut self.synapses {
            if rng.chance(m.weight_fraction) {
                s.weight = (s.weight + rng.gauss() * m.weight_sigma).clamp(0.0, DENDRITE_MAX_STRENGTH);
            }
            if rng.chance(m.rewire) {
                // Rewire the presynaptic target.
                s.pre = rng.below(TOTAL_NEURONS) as u32;
            }
        }
        // Structural mutation. Counts are *expected numbers* per child so big genomes can take
        // many small steps. New connections are biased toward the input->output pathway.
        let count = |rng: &mut Rng, expected: f32| expected as usize + rng.chance(expected.fract()) as usize;
        for _ in 0..count(rng, m.add_synapse) {
            let post = if rng.chance(0.35) {
                TOTAL_NEURONS - OUTPUT_NEURONS + rng.below(OUTPUT_NEURONS)
            } else {
                INPUT_NEURONS + rng.below(TOTAL_NEURONS - INPUT_NEURONS)
            };
            let pre = if rng.chance(0.35) { rng.below(INPUT_NEURONS) } else { rng.below(TOTAL_NEURONS) };
            if pre == post {
                continue;
            }
            let gain = if self.neurons[pre].inhibitory { INHIBITORY_GAIN } else { 1.0 };
            self.synapses.push(SynapseGene {
                pre: pre as u32,
                post: post as u32,
                weight: PROMOTED_STRENGTH * gain,
                delay: 1 + rng.below(max_delay_ticks() as usize) as u8,
            });
        }
        // Remove whole hidden neurons (all their connections), the only way to shrink the
        // working-neuron count that `neuron_cost` rewards.
        for _ in 0..count(rng, m.remove_neuron) {
            let n = (INPUT_NEURONS + rng.below(TOTAL_NEURONS - INPUT_NEURONS - OUTPUT_NEURONS)) as u32;
            self.synapses.retain(|s| s.pre != n && s.post != n);
        }
        for _ in 0..count(rng, m.remove_synapse) {
            if !self.synapses.is_empty() {
                let k = rng.below(self.synapses.len());
                self.synapses.swap_remove(k);
            }
        }        let first_out = TOTAL_NEURONS - OUTPUT_NEURONS;
        for (i, n) in self.neurons.iter_mut().enumerate() {
            if rng.chance(m.neuron_param) {
                n.threshold = (n.threshold + rng.gauss() * THRESHOLD_MUTATION_RANGE)
                    .clamp(THRESHOLD_MIN, THRESHOLD_MAX);
                n.tau_ms = (n.tau_ms + rng.gauss()).clamp(3.0, 40.0);
            }
            if i >= INPUT_NEURONS && i < first_out && rng.chance(m.flip_type) {
                n.inhibitory = !n.inhibitory;
            }
        }
        for (v, lo, hi) in self.hyper.fields() {
            if rng.chance(m.hyper) {
                *v = (*v * (1.0 + 0.2 * rng.gauss())).clamp(lo, hi);
            }
        }
    }

    /// Per-neuron crossover: each neuron (with its incoming synapses) comes whole from one parent.
    pub fn crossover(a: &Genome, b: &Genome, rng: &mut Rng) -> Genome {
        let from_a: Vec<bool> = (0..TOTAL_NEURONS).map(|_| rng.chance(0.5)).collect();
        let neurons = (0..TOTAL_NEURONS)
            .map(|i| if from_a[i] { a.neurons[i].clone() } else { b.neurons[i].clone() })
            .collect();
        let synapses = a
            .synapses
            .iter()
            .filter(|s| from_a[s.post as usize])
            .chain(b.synapses.iter().filter(|s| !from_a[s.post as usize]))
            .cloned()
            .collect();
        let hyper = if rng.chance(0.5) { a.hyper.clone() } else { b.hyper.clone() };
        Genome { hyper, neurons, synapses }
    }

    /// Hidden neurons that actually participate: wired both in and out. The rest are dead weight
    /// (and could be dropped from a deployed net).
    pub fn active_hidden_neurons(&self) -> usize {
        let mut has_in = vec![false; TOTAL_NEURONS];
        let mut has_out = vec![false; TOTAL_NEURONS];
        for s in &self.synapses {
            let (pre, post) = (s.pre as usize, s.post as usize);
            if pre < TOTAL_NEURONS && post < TOTAL_NEURONS && pre != post {
                has_out[pre] = true;
                has_in[post] = true;
            }
        }
        (INPUT_NEURONS..TOTAL_NEURONS - OUTPUT_NEURONS)
            .filter(|&i| has_in[i] && has_out[i])
            .count()
    }

    /// Cheap genome distance: differing synapse slots plus parameter differences.
    pub fn distance(&self, other: &Genome) -> f32 {
        use std::collections::HashMap;
        let key = |s: &SynapseGene| ((s.pre as u64) << 32) | s.post as u64;
        let mine: HashMap<u64, f32> = self.synapses.iter().map(|s| (key(s), s.weight)).collect();
        let theirs: HashMap<u64, f32> = other.synapses.iter().map(|s| (key(s), s.weight)).collect();
        let mut d = 0.0;
        for (k, w) in &mine {
            d += match theirs.get(k) {
                Some(w2) => (w - w2).abs() / DENDRITE_MAX_STRENGTH,
                None => 1.0,
            };
        }
        d += theirs.keys().filter(|k| !mine.contains_key(k)).count() as f32;
        d += self
            .neurons
            .iter()
            .zip(&other.neurons)
            .map(|(x, y)| {
                (x.inhibitory != y.inhibitory) as u8 as f32 + (x.threshold - y.threshold).abs() * 0.1
            })
            .sum::<f32>();
        d
    }

    // ---- Persistence (plain text; no external dependencies) ----

    pub fn to_text(&self) -> String {
        let mut out = String::new();
        let mut h = self.hyper.clone();
        let _ = writeln!(out, "genome {} {}", self.neurons.len(), self.synapses.len());
        let vals: Vec<f32> = h.fields().iter().map(|(v, _, _)| **v).collect();
        let _ = writeln!(out, "hyper {}", vals.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" "));
        for n in &self.neurons {
            let _ = writeln!(out, "n {} {} {}", n.inhibitory as u8, n.threshold, n.tau_ms);
        }
        for s in &self.synapses {
            let _ = writeln!(out, "s {} {} {} {}", s.pre, s.post, s.weight, s.delay);
        }
        out
    }

    pub fn from_text(text: &str) -> Option<Genome> {
        let mut g = Genome { hyper: Hyper::default(), neurons: vec![], synapses: vec![] };
        for line in text.lines() {
            let mut p = line.split_whitespace();
            match p.next()? {
                "genome" => {}
                "hyper" => {
                    let vals: Vec<f32> = p.map(|v| v.parse().ok()).collect::<Option<_>>()?;
                    for ((slot, _, _), v) in g.hyper.fields().into_iter().zip(vals) {
                        *slot = v;
                    }
                }
                "n" => g.neurons.push(NeuronGene {
                    inhibitory: p.next()?.parse::<u8>().ok()? != 0,
                    threshold: p.next()?.parse().ok()?,
                    tau_ms: p.next()?.parse().ok()?,
                }),
                "s" => g.synapses.push(SynapseGene {
                    pre: p.next()?.parse().ok()?,
                    post: p.next()?.parse().ok()?,
                    weight: p.next()?.parse().ok()?,
                    delay: p.next()?.parse().ok()?,
                }),
                _ => return None,
            }
        }
        (g.neurons.len() == TOTAL_NEURONS).then_some(g)
    }
}

#[derive(Clone, Debug)]
pub struct MutationRates {
    pub weight_fraction: f32,
    pub weight_sigma: f32,
    pub rewire: f32,
    pub add_synapse: f32,
    pub remove_synapse: f32,
    /// Expected number of hidden neurons fully disconnected per child.
    pub remove_neuron: f32,
    pub neuron_param: f32,
    pub flip_type: f32,
    pub hyper: f32,
}

impl Default for MutationRates {
    fn default() -> Self {
        Self {
            weight_fraction: 0.1,
            weight_sigma: 0.2,
            rewire: 0.01,
            add_synapse: 2.0,
            remove_synapse: 1.5,
            remove_neuron: 0.5,
            neuron_param: 0.02,
            flip_type: 0.002,
            hyper: 0.1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_roundtrip() {
        let g = Genome::random(1);
        let text = g.to_text();
        let back = Genome::from_text(&text).unwrap();
        assert_eq!(g, back);
    }

    #[test]
    fn mutation_changes_and_crossover_is_valid() {
        let a = Genome::random(1);
        let mut b = Genome::random(2);
        let mut rng = Rng::new(3);
        let before = b.clone();
        for _ in 0..20 {
            b.mutate(&mut rng, &MutationRates::default());
        }
        assert!(b.distance(&before) > 0.0);
        let c = Genome::crossover(&a, &b, &mut rng);
        assert_eq!(c.neurons.len(), TOTAL_NEURONS);
    }
}
