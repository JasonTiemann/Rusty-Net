// The simulation core: a flat struct-of-arrays, event-driven (push) spiking network.
//
// * Neurons are leaky integrate-and-fire with a refractory period, reset below rest, a potential
//   floor, background noise and an adaptive threshold (homeostasis).
// * Synapses live in a preallocated pool. Each presynaptic neuron has a fixed-capacity outgoing
//   list and each postsynaptic neuron a fixed-capacity incoming list (indices into the pool), so
//   a spike costs O(out-degree) and nothing is allocated while running.
// * Spikes are delivered through a ring buffer of per-neuron accumulators (synaptic delays).
// * Dale's law: each neuron has a fixed sign; weights are non-negative magnitudes.
// * Learning is three-factor: STDP-shaped eligibility traces (decayed lazily) multiplied by a
//   phasic dopamine signal. Structural plasticity uses a small per-neuron candidate pool whose
//   correlations are updated only on spike events and whose promotions happen in a periodic
//   maintenance pass.
use super::genome::{max_delay_ticks, Genome, Hyper, NeuronGene, SynapseGene};
use super::rng::Rng;
use crate::constants::*;

const N: usize = TOTAL_NEURONS;
const FIRST_OUT: usize = N - OUTPUT_NEURONS;
const RING: usize = 16;
const FREE: u32 = u32::MAX;
const ELIG_TABLE: usize = 2048;
const TRACE_MAX: f32 = 2.0;
const WORDS: usize = N.div_ceil(64);

#[inline]
fn decay(tau_ms: f32) -> f32 {
    (-SIM_DT_MS / tau_ms.max(SIM_DT_MS * 0.01)).exp()
}

pub struct Simulation {
    learning: bool,
    hyper: Hyper,
    rng: Rng,
    tick: u32,

    // ---- neurons ----
    v: Vec<f32>,
    thr: Vec<f32>,
    thr_base: Vec<f32>,
    leak: Vec<f32>,
    tau_ms: Vec<f32>,
    refr: Vec<u8>,
    sign: Vec<f32>,
    inhib: Vec<bool>,
    rate: Vec<f32>,
    trace: Vec<f32>,
    fired: [u64; WORDS],
    fired_list: Vec<u32>,
    out_rate: [f32; OUTPUT_NEURONS],
    ring: Vec<f32>,

    // ---- synapse pool ----
    s_pre: Vec<u32>,
    s_post: Vec<u32>, // FREE when unused
    s_w: Vec<f32>,
    /// Inherited (genome / promotion-time) strength; learning is bounded around it.
    s_w0: Vec<f32>,
    s_elig: Vec<f32>,
    s_elig_t: Vec<u32>,
    s_delay: Vec<u8>,
    free: Vec<u32>,
    out_idx: Vec<u32>,
    out_len: Vec<u16>,
    in_idx: Vec<u32>,
    in_len: Vec<u16>,
    /// Incoming synapse count at construction (growth is capped relative to it).
    in_len0: Vec<u16>,
    live: usize,

    // ---- candidate pool (learning only): index = neuron * CAND_POOL + slot ----
    cand_pre: Vec<u32>,
    cand_corr: Vec<f32>,
    cand_t: Vec<u32>,
    reward_trace: f32,

    // ---- precomputed factors ----
    trace_decay: f32,
    rate_alpha: f32,
    out_decay: f32,
    reward_alpha: f32,
    cand_decay: f32,
    refractory_ticks: u8,
    elig_table: Vec<f32>,
}

impl Simulation {
    pub fn new(seed: u64, learning: bool) -> Self {
        Self::from_genome(&Genome::random(seed), seed, learning)
    }

    pub fn from_genome(g: &Genome, seed: u64, learning: bool) -> Self {
        let elig_decay = decay(ELIG_TAU_MS);
        let mut elig_table: Vec<f32> = (0..ELIG_TABLE).map(|i| elig_decay.powi(i as i32)).collect();
        elig_table[ELIG_TABLE - 1] = 0.0;
        let max_syn = N * IN_CAP;
        let cand = if learning { N * CAND_POOL } else { 0 };

        let mut s = Self {
            learning,
            hyper: g.hyper.clone(),
            rng: Rng::new(seed),
            tick: 0,
            v: vec![0.0; N],
            thr: g.neurons.iter().map(|n| n.threshold).collect(),
            thr_base: g.neurons.iter().map(|n| n.threshold).collect(),
            leak: g.neurons.iter().map(|n| decay(n.tau_ms)).collect(),
            tau_ms: g.neurons.iter().map(|n| n.tau_ms).collect(),
            refr: vec![0; N],
            sign: g.neurons.iter().map(|n| if n.inhibitory { -1.0 } else { 1.0 }).collect(),
            inhib: g.neurons.iter().map(|n| n.inhibitory).collect(),
            rate: vec![g.hyper.target_rate; N],
            trace: vec![0.0; N],
            fired: [0; WORDS],
            fired_list: Vec::with_capacity(N),
            out_rate: [0.0; OUTPUT_NEURONS],
            ring: vec![0.0; RING * N],
            s_pre: vec![0; max_syn],
            s_post: vec![FREE; max_syn],
            s_w: vec![0.0; max_syn],
            s_w0: vec![0.0; max_syn],
            s_elig: vec![0.0; max_syn],
            s_elig_t: vec![0; max_syn],
            s_delay: vec![1; max_syn],
            free: (0..max_syn as u32).rev().collect(),
            out_idx: vec![0; N * OUT_CAP],
            out_len: vec![0; N],
            in_idx: vec![0; N * IN_CAP],
            in_len: vec![0; N],
            in_len0: vec![0; N],
            live: 0,
            cand_pre: vec![0; cand],
            cand_corr: vec![0.0; cand],
            cand_t: vec![0; cand],
            reward_trace: 0.0,
            trace_decay: decay(TRACE_TAU_MS),
            rate_alpha: 1.0 - decay(RATE_TAU_MS),
            out_decay: decay(OUTPUT_RATE_TAU_MS),
            reward_alpha: 1.0 - decay(REWARD_TRACE_TAU_MS),
            cand_decay: decay(CAND_TAU_MS),
            refractory_ticks: (REFRACTORY_MS / SIM_DT_MS).round() as u8,
            elig_table,
        };
        // Postsynaptic neurons that are inputs never receive synapses.
        for syn in &g.synapses {
            let (pre, post) = (syn.pre as usize, syn.post as usize);
            if pre < N && post < N {
                s.add_synapse(pre, post, syn.weight, syn.delay);
            }
        }
        s.in_len0 = s.in_len.clone();
        if learning {
            for post in INPUT_NEURONS..N {
                for c in 0..CAND_POOL {
                    s.refill_candidate(post, c);
                }
            }
        }
        s
    }

    // ---------------------------------------------------------------- queries

    pub fn outputs(&self) -> [f32; OUTPUT_NEURONS] {
        self.out_rate
    }
    pub fn synapse_count(&self) -> usize {
        self.live
    }
    pub fn is_learning(&self) -> bool {
        self.learning
    }
    /// Spikes of the most recent tick.
    pub fn last_spikes(&self) -> &[u32] {
        &self.fired_list
    }
    /// Mean firing probability per tick of non-input neurons (slow average).
    pub fn mean_rate(&self) -> f32 {
        self.rate[INPUT_NEURONS..].iter().sum::<f32>() / (N - INPUT_NEURONS) as f32
    }

    /// Snapshot of the current structure (including learned weights, thresholds from the genome).
    pub fn get_genome(&self) -> Genome {
        let neurons = (0..N)
            .map(|i| NeuronGene { inhibitory: self.inhib[i], threshold: self.thr_base[i], tau_ms: self.tau_ms[i] })
            .collect();
        let synapses = (0..self.s_post.len())
            .filter(|&s| self.s_post[s] != FREE)
            .map(|s| SynapseGene {
                pre: self.s_pre[s],
                post: self.s_post[s],
                weight: self.s_w[s],
                delay: self.s_delay[s],
            })
            .collect();
        Genome { hyper: self.hyper.clone(), neurons, synapses }
    }

    // ---------------------------------------------------------------- structure

    fn has_fired(&self, i: usize) -> bool {
        self.fired[i >> 6] >> (i & 63) & 1 != 0
    }

    fn in_slice(&self, post: usize) -> &[u32] {
        &self.in_idx[post * IN_CAP..post * IN_CAP + self.in_len[post] as usize]
    }

    fn connected(&self, pre: usize, post: usize) -> bool {
        self.in_slice(post).iter().any(|&s| self.s_pre[s as usize] as usize == pre)
    }

    /// Adds a synapse if there is room and it is valid. Returns whether it was added.
    fn add_synapse(&mut self, pre: usize, post: usize, w: f32, delay: u8) -> bool {
        if pre == post
            || post < INPUT_NEURONS
            || self.in_len[post] as usize >= IN_CAP
            || self.out_len[pre] as usize >= OUT_CAP
            || self.connected(pre, post)
        {
            return false;
        }
        let Some(s) = self.free.pop() else { return false };
        let si = s as usize;
        self.s_pre[si] = pre as u32;
        self.s_post[si] = post as u32;
        self.s_w[si] = w.clamp(0.0, DENDRITE_MAX_STRENGTH);
        self.s_w0[si] = self.s_w[si];
        self.s_elig[si] = 0.0;
        self.s_elig_t[si] = self.tick;
        self.s_delay[si] = delay.clamp(1, max_delay_ticks());
        self.out_idx[pre * OUT_CAP + self.out_len[pre] as usize] = s;
        self.out_len[pre] += 1;
        self.in_idx[post * IN_CAP + self.in_len[post] as usize] = s;
        self.in_len[post] += 1;
        self.live += 1;
        true
    }

    fn remove_synapse(&mut self, s: u32) {
        let si = s as usize;
        let (pre, post) = (self.s_pre[si] as usize, self.s_post[si] as usize);
        let o = &mut self.out_idx[pre * OUT_CAP..pre * OUT_CAP + self.out_len[pre] as usize];
        if let Some(k) = o.iter().position(|&x| x == s) {
            o.swap(k, self.out_len[pre] as usize - 1);
            self.out_len[pre] -= 1;
        }
        let i = &mut self.in_idx[post * IN_CAP..post * IN_CAP + self.in_len[post] as usize];
        if let Some(k) = i.iter().position(|&x| x == s) {
            i.swap(k, self.in_len[post] as usize - 1);
            self.in_len[post] -= 1;
        }
        self.s_post[si] = FREE;
        self.free.push(s);
        self.live -= 1;
    }

    fn random_delay(&mut self) -> u8 {
        1 + self.rng.below(max_delay_ticks() as usize) as u8
    }

    fn syn_strength_for(&self, pre: usize, base: f32) -> f32 {
        if self.inhib[pre] { base * INHIBITORY_GAIN } else { base }
    }

    /// Random presynaptic partner not already connected, not self, not already a candidate.
    fn random_pre(&mut self, post: usize) -> Option<usize> {
        for _ in 0..16 {
            let p = self.rng.below(N);
            if p == post || self.connected(p, post) {
                continue;
            }
            if self.learning {
                let base = post * CAND_POOL;
                if self.cand_pre[base..base + CAND_POOL].contains(&(p as u32)) {
                    continue;
                }
            }
            return Some(p);
        }
        None
    }

    fn refill_candidate(&mut self, post: usize, slot: usize) {
        let k = post * CAND_POOL + slot;
        match self.random_pre(post) {
            Some(p) => {
                self.cand_pre[k] = p as u32;
                self.cand_corr[k] = 0.0;
                self.cand_t[k] = self.tick;
            }
            None => {
                // Park the slot on self with zero correlation; it can never fire a promotion.
                self.cand_pre[k] = post as u32;
                self.cand_corr[k] = 0.0;
            }
        }
    }

    // ---------------------------------------------------------------- dynamics

    #[inline]
    fn elig_now(&self, s: usize, t: u32) -> f32 {
        let dt = t.wrapping_sub(self.s_elig_t[s]) as usize;
        self.s_elig[s] * self.elig_table[dt.min(ELIG_TABLE - 1)]
    }

    #[inline]
    fn bump_elig(&mut self, s: usize, t: u32, delta: f32) {
        let e = (self.elig_now(s, t) + delta).clamp(-ELIG_MAX, ELIG_MAX);
        self.s_elig[s] = e;
        self.s_elig_t[s] = t;
    }

    /// Advances the network one tick.
    pub fn step(&mut self, inputs: &[f32; INPUT_NEURONS], dopamine: f32) {
        self.tick = self.tick.wrapping_add(1);
        let t = self.tick;
        let base = (t as usize % RING) * N;
        self.fired = [0; WORDS];
        self.fired_list.clear();

        // Phase A: integrate and decide who spikes.
        for i in 0..N {
            self.trace[i] *= self.trace_decay;
            let fire = if i < INPUT_NEURONS {
                self.rng.f32() < inputs[i].clamp(0.0, 1.0) * INPUT_MAX_SPIKE_PROB
            } else {
                let acc = std::mem::take(&mut self.ring[base + i]);
                let noise = self.hyper.noise_amp * self.rng.signed();
                let mut v = (self.v[i] * self.leak[i] + acc + noise).max(V_MIN);
                let mut fire = false;
                if self.refr[i] > 0 {
                    self.refr[i] -= 1;
                    v = V_RESET;
                } else if v >= self.thr[i] {
                    fire = true;
                    v = V_RESET;
                    self.refr[i] = self.refractory_ticks;
                }
                self.v[i] = v;
                // Homeostasis: nudge the threshold toward the target firing rate.
                self.rate[i] += (fire as u8 as f32 - self.rate[i]) * self.rate_alpha;
                self.thr[i] = (self.thr[i]
                    + THRESHOLD_ADAPT_RATE * (self.rate[i] - self.hyper.target_rate))
                    .clamp(
                        (self.thr_base[i] * HOMEOSTASIS_MIN_FACTOR).max(THRESHOLD_MIN),
                        (self.thr_base[i] * HOMEOSTASIS_MAX_FACTOR).min(THRESHOLD_MAX),
                    );
                fire
            };
            if fire {
                self.fired[i >> 6] |= 1 << (i & 63);
                self.fired_list.push(i as u32);
            }
        }

        // Output firing-rate traces (nothing is lost between reads).
        for o in 0..OUTPUT_NEURONS {
            let spike = self.has_fired(FIRST_OUT + o) as u8 as f32;
            self.out_rate[o] = (self.out_rate[o] * self.out_decay
                + spike * (1.0 - self.out_decay) * OUTPUT_RATE_GAIN)
                .min(1.0);
        }

        // Phase B: push spikes along outgoing synapses; update eligibility on spike events.
        for k in 0..self.fired_list.len() {
            let f = self.fired_list[k] as usize;
            let sign = self.sign[f];
            if self.learning {
                // f is postsynaptic: pre-before-post pairs become eligible for potentiation.
                for j in 0..self.in_len[f] as usize {
                    let s = self.in_idx[f * IN_CAP + j] as usize;
                    let pre = self.s_pre[s] as usize;
                    let tr = self.trace[pre];
                    if tr > 0.0 {
                        self.bump_elig(s, t, STDP_A_PLUS * tr);
                    }
                }
            }
            for j in 0..self.out_len[f] as usize {
                let s = self.out_idx[f * OUT_CAP + j] as usize;
                let post = self.s_post[s] as usize;
                let slot = (t as usize + self.s_delay[s] as usize) % RING;
                self.ring[slot * N + post] += sign * self.s_w[s];
                if self.learning {
                    // f is presynaptic: post-before-pre pairs become eligible for depression.
                    let tr = self.trace[post];
                    if tr > 0.0 {
                        self.bump_elig(s, t, -STDP_A_MINUS * tr);
                    }
                }
            }
        }

        if self.learning {
            self.update_candidates(t);
        }

        // Phase C: spike traces (after the pairing above so same-tick spikes don't pair).
        for k in 0..self.fired_list.len() {
            let f = self.fired_list[k] as usize;
            self.trace[f] = (self.trace[f] + 1.0).min(TRACE_MAX);
        }

        if self.learning {
            self.reward_trace += (dopamine.max(0.0) - self.reward_trace) * self.reward_alpha;
            if dopamine.abs() > DOPAMINE_THRESHOLD {
                self.apply_dopamine(dopamine, t);
            }
            if t % MAINTENANCE_INTERVAL == 0 {
                self.maintenance(t);
            }
        }
    }

    /// Candidates change only when their presynaptic neuron or their post neuron spikes.
    fn update_candidates(&mut self, t: u32) {
        for post in INPUT_NEURONS..N {
            let post_fired = self.has_fired(post);
            let post_quiet = self.trace[post] < CAND_POST_QUIET;
            if !post_fired && !post_quiet {
                continue;
            }
            for c in 0..CAND_POOL {
                let k = post * CAND_POOL + c;
                let pre = self.cand_pre[k] as usize;
                if pre == post {
                    continue;
                }
                let ltp = post_fired && self.trace[pre] > CAND_TRACE_MIN;
                let ltd = !post_fired && self.has_fired(pre);
                if !ltp && !ltd {
                    continue;
                }
                // Lazy decay since the last touch.
                let dt = t.wrapping_sub(self.cand_t[k]).min(100_000) as i32;
                let mut corr = self.cand_corr[k] * self.cand_decay.powi(dt);
                if ltp {
                    corr += self.hyper.cand_ltp * self.trace[pre].min(1.0) * (1.0 - corr);
                } else {
                    corr -= CAND_LTD * corr;
                }
                self.cand_corr[k] = corr;
                self.cand_t[k] = t;
            }
        }
    }

    /// dw = lr * dopamine * eligibility for every live synapse.
    fn apply_dopamine(&mut self, da: f32, t: u32) {
        let gain = self.hyper.dopamine_lr * da;
        for s in 0..self.s_post.len() {
            if self.s_post[s] == FREE {
                continue;
            }
            let e = self.elig_now(s, t);
            if e == 0.0 {
                continue;
            }
            self.s_elig[s] = e;
            self.s_elig_t[s] = t;
            // Learning may only move a synapse within a band around its inherited strength, so
            // a long run of bad luck (or constant punishment) can't erase evolved wiring.
            let w0 = self.s_w0[s];
            self.s_w[s] = (self.s_w[s] + gain * e)
                .clamp(w0 * LEARNED_WEIGHT_MIN_FACTOR, (w0 * LEARNED_WEIGHT_MAX_FACTOR).min(DENDRITE_MAX_STRENGTH));
        }
    }

    /// Periodic structural pass: prune weak synapses, promote the best candidates (dopamine-gated,
    /// capped per neuron), rotate stale candidates and occasionally grow a random synapse.
    fn maintenance(&mut self, t: u32) {
        let gate_open = self.reward_trace > PROMOTE_DOPAMINE_GATE;
        for post in INPUT_NEURONS..N {
            // Prune.
            let mut weak = [0u32; IN_CAP];
            let mut n_weak = 0;
            for &s in self.in_slice(post) {
                if self.s_w[s as usize] < self.hyper.prune_weight {
                    weak[n_weak] = s;
                    n_weak += 1;
                }
            }
            for &s in &weak[..n_weak] {
                self.remove_synapse(s);
            }

            // Structural growth is capped relative to the inherited wiring and only happens while
            // rewards are arriving, so a long run can't fill the net with random synapses.
            let room = (self.in_len[post] as usize) < self.in_len0[post] as usize + MAX_EXTRA_SYNAPSES;

            // Promote.
            if gate_open && room {
                for _ in 0..MAX_PROMOTIONS_PER_PASS {
                    let mut best: Option<(usize, f32)> = None;
                    for c in 0..CAND_POOL {
                        let k = post * CAND_POOL + c;
                        if self.cand_pre[k] as usize == post {
                            continue;
                        }
                        let dt = t.wrapping_sub(self.cand_t[k]).min(100_000) as i32;
                        let corr = self.cand_corr[k] * self.cand_decay.powi(dt);
                        if corr > self.hyper.promote_threshold && best.is_none_or(|(_, b)| corr > b) {
                            best = Some((c, corr));
                        }
                    }
                    let Some((c, _)) = best else { break };
                    let pre = self.cand_pre[post * CAND_POOL + c] as usize;
                    let (w, d) = (self.syn_strength_for(pre, PROMOTED_STRENGTH), self.random_delay());
                    self.add_synapse(pre, post, w, d);
                    self.refill_candidate(post, c);
                }
            }

            // Rotate the weakest candidate so the pool keeps sampling new partners.
            let mut worst = (0, f32::MAX);
            for c in 0..CAND_POOL {
                let k = post * CAND_POOL + c;
                let dt = t.wrapping_sub(self.cand_t[k]).min(100_000) as i32;
                let corr = self.cand_corr[k] * self.cand_decay.powi(dt);
                if corr < worst.1 {
                    worst = (c, corr);
                }
            }
            if worst.1 < self.hyper.promote_threshold * 0.2 {
                self.refill_candidate(post, worst.0);
            }

            // Random growth.
            if gate_open && room && self.rng.chance(self.hyper.grow_prob) {
                if let Some(pre) = self.random_pre(post) {
                    let (w, d) = (self.syn_strength_for(pre, PROMOTED_STRENGTH), self.random_delay());
                    self.add_synapse(pre, post, w, d);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(sim: &mut Simulation, ticks: usize, input: f32, da: f32) -> usize {
        let inputs = [input; INPUT_NEURONS];
        let mut spikes = 0;
        for _ in 0..ticks {
            sim.step(&inputs, da);
            spikes += sim.last_spikes().len();
        }
        spikes
    }

    #[test]
    fn deterministic_for_a_seed() {
        let mut a = Simulation::new(7, true);
        let mut b = Simulation::new(7, true);
        run(&mut a, 2000, 0.6, 0.0);
        run(&mut b, 2000, 0.6, 0.0);
        assert_eq!(a.outputs(), b.outputs());
        assert_eq!(a.synapse_count(), b.synapse_count());
    }

    #[test]
    fn activity_is_neither_dead_nor_saturated() {
        let mut sim = Simulation::new(1, true);
        run(&mut sim, 5000, 0.6, 0.0);
        let spikes = run(&mut sim, 5000, 0.6, 0.0) as f32;
        let per_neuron_tick = spikes / (5000.0 * TOTAL_NEURONS as f32);
        println!("firing prob/neuron/tick = {per_neuron_tick}, mean_rate = {}", sim.mean_rate());
        assert!(per_neuron_tick > 0.001, "dead network");
        assert!(per_neuron_tick < 0.25, "saturated network");
    }

    #[test]
    fn silent_input_gives_sparse_activity() {
        let mut sim = Simulation::new(2, false);
        let spikes = run(&mut sim, 3000, 0.0, 0.0);
        assert!((spikes as f32) < 3000.0 * TOTAL_NEURONS as f32 * 0.1);
    }

    #[test]
    fn dopamine_changes_weights_only_with_eligibility() {
        let mut sim = Simulation::new(3, true);
        run(&mut sim, 2000, 0.8, 0.0);
        let before: f32 = sim.s_w.iter().sum();
        run(&mut sim, 500, 0.8, 5.0);
        let after: f32 = sim.s_w.iter().sum();
        assert!(after != before);
        for (&w, &p) in sim.s_w.iter().zip(&sim.s_post) {
            if p != FREE {
                assert!((0.0..=DENDRITE_MAX_STRENGTH).contains(&w));
            }
        }
    }

    #[test]
    fn structure_stays_consistent_under_learning() {
        let mut sim = Simulation::new(4, true);
        for round in 0..20 {
            run(&mut sim, MAINTENANCE_INTERVAL as usize, 0.7, if round % 2 == 0 { 8.0 } else { 0.0 });
        }
        let in_total: usize = sim.in_len.iter().map(|&l| l as usize).sum();
        let out_total: usize = sim.out_len.iter().map(|&l| l as usize).sum();
        assert_eq!(in_total, sim.synapse_count());
        assert_eq!(out_total, sim.synapse_count());
        assert_eq!(sim.synapse_count() + sim.free.len(), sim.s_post.len());
    }

    #[test]
    fn genome_roundtrip_preserves_structure() {
        let sim = Simulation::new(5, false);
        let g = sim.get_genome();
        let sim2 = Simulation::from_genome(&g, 5, false);
        assert_eq!(sim.synapse_count(), sim2.synapse_count());
    }
}
