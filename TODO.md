# TODO

Combined from three audits (performance, biological realism, correctness/API). Items are grouped by theme and ordered roughly by impact.

## 1. Learning rule (highest impact)

- [ ] **Stop rewarding shared silence.** `Dendrite::adjust_correlation` (dendrite.rs ~L21–27) treats `last_fire[target] == self_fire` as a match, so "both silent" counts. With sparse firing nearly every pair saturates at +1 within ~10 ticks.
  - Update only when the presynaptic neuron fired: potentiate if post fires, depress if not.
  - Better: replace with STDP using pre/post spike traces, updated only on spike events (also cheaper).
- [ ] **Fix promotion flooding.** On the first dopamine event, `reorg_dendrites` promotes almost every potential dendrite (all 87 candidates per neuron pass the 0.5 threshold) at strength 1.0 against a firing threshold of 3.0, which should cause runaway firing everywhere.
  - Drive promotion/demotion by sustained high/low eligibility over a long window, not a single fast-moving value.
  - Prune weak synapses with a small chance of growing new random ones.
- [ ] **Three-factor dopamine rule with eligibility trace.**
  - Currently `dopamine_adjust` only touches synapses whose target fired this tick, so late reward has no effect.
  - Dopamine decays at 0.001/tick, so a +10 bonus stays above threshold ~2,300 ticks and reinforces whatever happens *after* the reward rather than before.
  - Per synapse (or lazily on pre/post spikes): `elig = elig * ELIG_DECAY + pre_trace[pre] * post_spiked`; when dopamine is present: `weight += LR * dopamine * elig` (Δw = dopamine × eligibility).
  - Eligibility trace should decay over hundreds of ms to seconds.
- [ ] **Make dopamine phasic.** Much faster decay; ideally drive with reward minus expected reward so predictable rewards stop pushing weights to the ±5 clamp.
- [ ] **Add homeostasis.** Per-neuron adaptive thresholds, synaptic scaling, or normalising total incoming weight, to hold a target firing rate and stop the network going silent or saturating.
- [ ] **Fix `LearningNeuron::from_base`.** Base dendrites have `correlation: None`, so both correlation and dopamine updates are no-ops (latent; `to_learning` is currently unused). Also replace its hardcoded `0.15` with a constant.
- [ ] **Starting dendrite correlation.** `LearningNeuron::new` marks starting dendrites with `correlation = Some(1.0)`, which seems arbitrary; justify or change.

## 2. Neuron model and biological realism

- [ ] **Time constants.** All constants are per tick, so leak, dopamine decay, correlation decay and learning speed depend on tick rate/CPU speed in unpaced `start_async`. Fix a simulated dt (e.g. 1 ms/tick) and express constants as time constants (dt/τ).
- [ ] **Excitatory/inhibitory neurons (Dale's law).** ~80% excitatory / ~20% inhibitory, with sign fixed per presynaptic neuron. Currently any synapse can flip sign, which is unbiological, destabilising, and leaves nothing to prevent runaway activity.
- [ ] **Neuron model.** Currently integrate-and-fire with exponential leak.
  - Add a refractory period (1–2 ticks; neurons can currently fire on consecutive ticks), reset to below-resting potential, and a floor on negative potential. `value` is currently unbounded.
  - Consider LIF with proper dt/τ or Izhikevich neurons (cheap; bursting and other patterns).
- [ ] **Background noise.** Add small membrane noise/background input. Currently the net is fully deterministic and silent until several inputs coincide, so the agent never explores.
- [ ] **Recurrence / wiring.** `(0..i).sample(...)` only picks lower-index targets, so the network is strictly feedforward (no loops, no working memory). Sample from all neurons, with a distance/locality-biased distribution, or use modules/layers.
- [ ] **Synaptic delays.** Real delays are 1–20 ms. Add a small ring buffer of pending spikes so timing is meaningful.
- [ ] **Input coding.** `InputNeuron` fires every tick while value ≥ 0.5, discarding magnitude. Use firing probability proportional to value (Poisson spike trains) or current injection proportional to value.
- [ ] **Output coding.** Read outputs as firing rates over a window rather than single-tick booleans (see also §4).

## 3. Performance and scaling

- [ ] **Drop the all-to-all candidate pool.** `LearningNeuron::new` builds a `Dendrite` for every one of `TOTAL_NEURONS` neurons and moves unused ones into `potential_dendrites`: O(N²) memory, and `adjust_correlation` runs over all N candidates every tick (O(N²) work) even though the brain is mostly silent (real cortex: ~1–5% spiking, sparse connectivity).
  - Keep a small random candidate pool per neuron and resample/rotate it periodically, or track only pairs that actually co-fire.
  - Every few hundred ticks, prune weak synapses and grow a few random new ones.
- [ ] **Event-driven (push, not poll).** Currently every neuron loops over every dendrite and checks `last_fire[target]`; cost scales with synapse count. Store outgoing connections per neuron (axon list, ideally CSR layout); when neuron j spikes, add its weight to its targets' accumulators. Cost then scales with spikes (typically 20–100× fewer).
- [ ] **Data-oriented layout.** Replace `[Neuron; N]` of enums holding `Vec<Dendrite>` (with `Option<f32>` correlations; pointer chasing and branching) with flat struct-of-arrays, e.g.:
  ```rust
  struct Net {
      v: Vec<f32>,          // membrane potential
      trace: Vec<f32>,      // "fired recently", per neuron
      out_start: Vec<u32>,  // synapses of neuron i: out_start[i]..out_start[i+1]
      out_target: Vec<u32>,
      weight: Vec<f32>,
      elig: Vec<f32>,
  }
  ```
  - `u32` targets and plain `f32` correlation shrink `Dendrite` from 24 to 12 bytes.
  - Store spikes as a bitset (`[u64; N/64]`) instead of `[bool; N]`.
  - Keep inputs as a separate slice.
  - Make learning a brain-level flag or compile-time/type choice instead of `Option` plus `Neuron::new_base`/`new_learning` dispatch; keep it out of the inner loop.
- [ ] **Move neurons to the heap.** `[Neuron; TOTAL_NEURONS]` is built on the stack, moved into the thread closure and back through `JoinHandle`; stack-overflow risk as N grows. Use `Box<[Neuron]>` or `Vec`.
- [ ] **Avoid by-value large arrays in `step`.** `each_mut().map(...)` returns a large array by value. Write into a preallocated "next" buffer and swap buffers.
- [ ] **Stop reorganising every tick.** `reorg_dendrites` runs every tick while dopamine is above threshold and allocates two `Vec`s via `extract_if`. Run it periodically (every N ticks) and in place (swap-remove or flags).
- [ ] **Parallelise later.** Each neuron only reads the previous frame, so the double buffer already makes it safe. Use rayon over neuron chunks (event-driven mode: per-thread accumulators merged, or shard by target). Won't pay off until N is in the thousands to tens of thousands.

## 4. `brain.rs` correctness and API

- [ ] **Share one core `Simulation` struct** between sync and async paths, which currently differ:
  - `run_one_frame` ignores `Brain::last_frame` state used by `spawn_loop`; `spawn_loop` starts from a fresh `last_run`.
  - `resolve_opposing_outputs` is only applied in the sync path (`run_one_frame`), not the async loop.
  - `run_one_frame` silently returns all-false while the async loop is running.
- [ ] **Preserve state on `stop()`.** The thread's `last_run` is discarded, so `last_frame` is stale when switching back to `run_one_frame`. Return it from the thread with the neurons.
- [ ] **Don't lose spikes in async outputs.** Outputs are f32 0/1 overwritten every tick, so a slow reader sees only the latest tick. Accumulate spike counts or publish an exponential/leaky firing-rate trace.
- [ ] **Reduce locking.** Each tick takes three mutex locks (inputs, outputs, dopamine), which at 87 neurons probably rivals the neuron math. `atomic_float` is already in `Cargo.toml`: use `AtomicF32` (or `AtomicU32` with `f32::to_bits`) for dopamine, or a lock-free triple buffer; inputs and outputs could share one lock. `set_input`/`nudge_input` should not stall the sim thread. Also pass inputs and `last_run` by reference.
- [ ] **Tick pacing.** `thread::sleep` on Windows has ~1–15 ms granularity, so `tick_hz` above ~100 is inaccurate. Use a spin-then-sleep loop or high-resolution timer.
- [ ] **Safe shutdown.** `stop()` calls `handle.join().unwrap()`, which panics inside `Drop` if the sim thread panicked. Handle the `Err`.
- [ ] **Reproducibility.** `rand::rng()` isn't seedable. Pass a seeded RNG into `new` so experiments can be repeated.
- [ ] **Input clamping consistency.** `nudge_input` clamps to [0,1] but `set_input`/`set_inputs` don't.

## 5. Cleanup / unused code

- [ ] `BaseNeuron::get_genome` has an unused parameter.
- [ ] Unused `crossterm` imports and `Feedback` in `dopamine.rs`.
- [ ] Unused `activation_history` in `InputNeuron`.
- [ ] Hardcoded `0.15` in `from_base` → named constant (see §1).
