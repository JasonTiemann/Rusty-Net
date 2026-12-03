// Population-level evolution over genomes. Environment-agnostic: the caller provides a task
// function that runs one episode on a fresh `Simulation` and returns a score.
//
// * Each individual is built from its genome with learning enabled and a per-individual seed
//   (Baldwinian: learned state is discarded every generation; only the genome is inherited).
// * Fitness = mean task score over several episodes, minus penalties for dead / saturated
//   networks and a small cost per synapse.
// * Selection: elitism + tournament. Variation: per-neuron crossover + mutation.
// * Individuals are evaluated in parallel with scoped threads (no shared mutable state).
use super::genome::{Genome, MutationRates};
use super::rng::Rng;
use super::sim::Simulation;
use std::io::Write;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct EvoConfig {
    pub population: usize,
    pub elites: usize,
    pub tournament: usize,
    pub episodes: usize,
    pub crossover_prob: f32,
    pub seed: u64,
    pub mutation: MutationRates,
    /// Mean firing probability per tick below / above which a network counts as dead / saturated.
    pub dead_rate: f32,
    pub saturated_rate: f32,
    pub rate_penalty: f32,
    pub synapse_cost: f32,
    /// Fitness cost per *working* hidden neuron (one with both incoming and outgoing synapses),
    /// i.e. a bonus for smaller nets. Neurons evolution leaves unwired are free.
    pub neuron_cost: f32,
    pub threads: usize,
    /// If set, best genome and stats are written here every `checkpoint_every` generations.
    pub checkpoint_dir: Option<PathBuf>,
    pub checkpoint_every: usize,
}

impl Default for EvoConfig {
    fn default() -> Self {
        Self {
            population: 32,
            elites: 2,
            tournament: 3,
            episodes: 3,
            crossover_prob: 0.5,
            seed: 1,
            mutation: MutationRates::default(),
            dead_rate: 0.002,
            saturated_rate: 0.25,
            rate_penalty: 1.0,
            synapse_cost: 0.0005,
            neuron_cost: 0.0005,
            threads: std::thread::available_parallelism().map_or(1, |n| n.get()),
            checkpoint_dir: None,
            checkpoint_every: 5,
        }
    }
}

#[derive(Clone, Debug)]
pub struct GenStats {
    pub generation: usize,
    pub best: f32,
    pub mean: f32,
    pub worst: f32,
    pub mean_firing_rate: f32,
    pub mean_synapses: f32,
    pub mean_neurons: f32,
    pub diversity: f32,
}

struct Scored {
    genome: Genome,
    fitness: f32,
    rate: f32,
    synapses: usize,
    neurons: usize,
}

/// Result of one episode of one individual.
#[derive(Clone, Debug)]
pub struct Episode {
    pub score: f32,
    pub rate: f32,
    pub synapses: usize,
}

impl Episode {
    pub fn from_sim(score: f32, sim: &Simulation) -> Self {
        Self { score, rate: sim.mean_rate(), synapses: sim.synapse_count() }
    }
}

fn run_episode<F>(g: &Genome, seed: u64, task: &F) -> Episode
where
    F: Fn(&mut Simulation, u64) -> f32 + Sync,
{
    let mut sim = Simulation::from_genome(g, seed, true);
    let score = task(&mut sim, seed);
    Episode::from_sim(score, &sim)
}

fn combine(g: &Genome, eps: &[Episode], cfg: &EvoConfig) -> Scored {
    let n = eps.len().max(1) as f32;
    let score = eps.iter().map(|e| e.score).sum::<f32>() / n;
    let rate = eps.iter().map(|e| e.rate).sum::<f32>() / n;
    let syn = eps.iter().map(|e| e.synapses as f32).sum::<f32>() / n;
    let penalty = if rate < cfg.dead_rate {
        (cfg.dead_rate - rate) / cfg.dead_rate
    } else if rate > cfg.saturated_rate {
        (rate - cfg.saturated_rate) / cfg.saturated_rate
    } else {
        0.0
    };
    let neurons = g.active_hidden_neurons();
    Scored {
        genome: g.clone(),
        fitness: score - cfg.rate_penalty * penalty - cfg.synapse_cost * syn - cfg.neuron_cost * neurons as f32,
        rate,
        synapses: syn as usize,
        neurons,
    }
}

/// Deterministic seed for episode `ep` of individual `id` in a generation.
pub fn episode_seed(cfg: &EvoConfig, generation: usize, id: usize, ep: usize) -> u64 {
    cfg.seed ^ ((generation as u64) << 32) ^ (id as u64).wrapping_mul(0x1000_0001) ^ (ep as u64).wrapping_mul(0x9E37)
}

/// Evaluates every (individual, episode) pair as an independent job; worker threads pull jobs from
/// a shared counter, so uneven episode lengths never leave cores idle.
fn evaluate_all<F>(pop: &[Genome], generation: usize, cfg: &EvoConfig, task: &F) -> Vec<Vec<Episode>>
where
    F: Fn(&mut Simulation, u64) -> f32 + Sync,
{
    let episodes = cfg.episodes.max(1);
    let jobs = pop.len() * episodes;
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results: Vec<std::sync::Mutex<Option<Episode>>> = (0..jobs).map(|_| std::sync::Mutex::new(None)).collect();

    std::thread::scope(|scope| {
        for _ in 0..cfg.threads.max(1).min(jobs) {
            scope.spawn(|| loop {
                let job = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if job >= jobs {
                    break;
                }
                let (id, ep) = (job / episodes, job % episodes);
                let seed = episode_seed(cfg, generation, id, ep);
                *results[job].lock().unwrap() = Some(run_episode(&pop[id], seed, task));
            });
        }
    });

    let mut eps = results.into_iter().map(|m| m.into_inner().unwrap().expect("job not run"));
    (0..pop.len()).map(|_| eps.by_ref().take(episodes).collect()).collect()
}

fn tournament<'a>(scored: &'a [Scored], k: usize, rng: &mut Rng) -> &'a Scored {
    (0..k.max(1))
        .map(|_| &scored[rng.below(scored.len())])
        .max_by(|a, b| a.fitness.total_cmp(&b.fitness))
        .unwrap()
}

fn stats(generation: usize, scored: &[Scored]) -> GenStats {
    let n = scored.len() as f32;
    let best = &scored[0];
    let mut diversity = 0.0;
    for s in &scored[1..] {
        diversity += best.genome.distance(&s.genome);
    }
    GenStats {
        generation,
        best: best.fitness,
        mean: scored.iter().map(|s| s.fitness).sum::<f32>() / n,
        worst: scored.last().unwrap().fitness,
        mean_firing_rate: scored.iter().map(|s| s.rate).sum::<f32>() / n,
        mean_synapses: scored.iter().map(|s| s.synapses as f32).sum::<f32>() / n,
        mean_neurons: scored.iter().map(|s| s.neurons as f32).sum::<f32>() / n,
        diversity: diversity / (n - 1.0).max(1.0),
    }
}

fn write_best(dir: &PathBuf, best: &Genome) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("best_genome.txt"), best.to_text())
}

fn append_stats(dir: &PathBuf, st: &GenStats) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join("stats.csv");
    let new = !path.exists();
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
    if new {
        writeln!(f, "generation,best,mean,worst,mean_firing_rate,mean_synapses,mean_neurons,diversity")?;
    }
    writeln!(
        f,
        "{},{},{},{},{},{},{},{}",
        st.generation, st.best, st.mean, st.worst, st.mean_firing_rate, st.mean_synapses, st.mean_neurons, st.diversity
    )
}

/// Generation-by-generation driver. Anything that can produce `Episode` results for
/// `population()` (a thread pool, a visible simulation, ...) can feed `finish_generation`.
pub struct Evolver {
    cfg: EvoConfig,
    rng: Rng,
    pop: Vec<Genome>,
    generation: usize,
    best_ever: Option<(f32, Genome)>,
    history: Vec<GenStats>,
}

impl Evolver {
    pub fn new(cfg: EvoConfig, initial: Option<Vec<Genome>>) -> Self {
        let mut pop: Vec<Genome> = initial.unwrap_or_default();
        let mut s = cfg.seed;
        while pop.len() < cfg.population {
            s = s.wrapping_add(1);
            pop.push(Genome::random(s));
        }
        pop.truncate(cfg.population);
        Self { rng: Rng::new(cfg.seed), cfg, pop, generation: 0, best_ever: None, history: Vec::new() }
    }

    pub fn config(&self) -> &EvoConfig {
        &self.cfg
    }
    pub fn population(&self) -> &[Genome] {
        &self.pop
    }
    pub fn generation(&self) -> usize {
        self.generation
    }
    pub fn history(&self) -> &[GenStats] {
        &self.history
    }
    pub fn best(&self) -> Option<&Genome> {
        self.best_ever.as_ref().map(|(_, g)| g)
    }
    pub fn episode_seed(&self, id: usize, ep: usize) -> u64 {
        episode_seed(&self.cfg, self.generation, id, ep)
    }

    /// Fitness of a single individual's finished episodes (same formula the selection uses).
    pub fn fitness_of(&self, id: usize, eps: &[Episode]) -> f32 {
        combine(&self.pop[id], eps, &self.cfg).fitness
    }

    /// Scores the generation (`results[i]` = episodes of `population()[i]`), logs/checkpoints it,
    /// and replaces the population with the next generation.
    pub fn finish_generation(&mut self, results: &[Vec<Episode>]) -> GenStats {
        let cfg = &self.cfg;
        let mut scored: Vec<Scored> = self.pop.iter().zip(results).map(|(g, eps)| combine(g, eps, cfg)).collect();
        scored.sort_by(|a, b| b.fitness.total_cmp(&a.fitness));
        let st = stats(self.generation, &scored);
        if self.best_ever.as_ref().is_none_or(|(f, _)| scored[0].fitness > *f) {
            self.best_ever = Some((scored[0].fitness, scored[0].genome.clone()));
        }
        if let Some(dir) = &cfg.checkpoint_dir {
            if let Err(e) = append_stats(dir, &st) {
                eprintln!("checkpoint failed: {e}");
            }
            if self.generation % cfg.checkpoint_every.max(1) == 0 {
                self.save_best();
            }
        }

        let mut next: Vec<Genome> = scored.iter().take(cfg.elites).map(|s| s.genome.clone()).collect();
        while next.len() < cfg.population {
            let a = tournament(&scored, cfg.tournament, &mut self.rng);
            let mut child = if self.rng.chance(cfg.crossover_prob) {
                let b = tournament(&scored, cfg.tournament, &mut self.rng);
                Genome::crossover(&a.genome, &b.genome, &mut self.rng)
            } else {
                a.genome.clone()
            };
            child.mutate(&mut self.rng, &cfg.mutation);
            next.push(child);
        }
        self.pop = next;
        self.generation += 1;
        self.history.push(st.clone());
        st
    }

    /// Writes the best genome found so far into the checkpoint directory (if configured).
    pub fn save_best(&self) {
        if let (Some(dir), Some(best)) = (&self.cfg.checkpoint_dir, self.best()) {
            if let Err(e) = write_best(dir, best) {
                eprintln!("checkpoint failed: {e}");
            }
        }
    }
}

/// Runs `generations` generations (optionally resuming from `initial`) and returns the best genome
/// found plus per-generation stats. `on_generation` is called after each generation for logging.
pub fn evolve<F>(
    cfg: &EvoConfig,
    generations: usize,
    initial: Option<Vec<Genome>>,
    task: F,
    mut on_generation: impl FnMut(&GenStats),
) -> (Genome, Vec<GenStats>)
where
    F: Fn(&mut Simulation, u64) -> f32 + Sync,
{
    let mut ev = Evolver::new(cfg.clone(), initial);
    for _ in 0..generations {
        let results = evaluate_all(ev.population(), ev.generation(), cfg, &task);
        let st = ev.finish_generation(&results);
        on_generation(&st);
    }
    ev.save_best();
    let best = ev.best().cloned().unwrap_or_else(|| Genome::random(cfg.seed));
    (best, ev.history)
}
/// Where `run_cli` keeps the best genome for a named task.
pub fn best_genome_path(name: &str) -> PathBuf {
    PathBuf::from("evolution").join(name).join("best_genome.txt")
}

/// Loads the best genome saved by a previous `run_cli` run (None if missing or incompatible,
/// e.g. the network size changed).
pub fn load_best(name: &str) -> Option<Genome> {
    Genome::from_text(&std::fs::read_to_string(best_genome_path(name)).ok()?)
}

/// Parsed `evolve` / `visual` command line.
pub struct CliSetup {
    pub cfg: EvoConfig,
    pub generations: usize,
    pub initial: Option<Vec<Genome>>,
}

/// Shared option parsing: `[--gens N] [--pop N] [--episodes N] [--seed N] [--threads N]
/// [--fresh]`. Resumes from the saved best genome unless `--fresh` is given, and checkpoints into
/// `evolution/<name>/`.
pub fn parse_cli(name: &str, args: &[String], mut cfg: EvoConfig) -> CliSetup {
    let mut generations = 100usize;
    let mut fresh = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut num = || it.next().and_then(|v| v.parse::<u64>().ok());
        match a.as_str() {
            "--gens" => generations = num().unwrap_or(100) as usize,
            "--pop" => cfg.population = num().unwrap_or(cfg.population as u64) as usize,
            "--episodes" => cfg.episodes = num().unwrap_or(cfg.episodes as u64) as usize,
            "--seed" => cfg.seed = num().unwrap_or(cfg.seed),
            "--threads" => cfg.threads = num().unwrap_or(cfg.threads as u64) as usize,
            "--fresh" => fresh = true,
            other => eprintln!("ignoring unknown option {other}"),
        }
    }
    cfg.checkpoint_dir = Some(PathBuf::from("evolution").join(name));

    let initial = if fresh {
        None
    } else {
        load_best(name).map(|best| {
            let mut rng = Rng::new(cfg.seed);
            (0..cfg.population)
                .map(|i| {
                    let mut g = best.clone();
                    if i > 0 {
                        g.mutate(&mut rng, &cfg.mutation);
                    }
                    g
                })
                .collect::<Vec<_>>()
        })
    };
    CliSetup { cfg, generations, initial }
}

/// Headless command-line front end (see `parse_cli`): prints per-generation metrics.
pub fn run_cli<F>(name: &str, args: &[String], cfg: EvoConfig, task: F)
where
    F: Fn(&mut Simulation, u64) -> f32 + Sync,
{
    let CliSetup { cfg, generations, initial } = parse_cli(name, args, cfg);
    println!(
        "evolving '{name}': {} generations, population {}, {} episodes each, {} threads{}",
        generations,
        cfg.population,
        cfg.episodes,
        cfg.threads,
        if initial.is_some() { " (resuming from saved best)" } else { "" }
    );
    evolve(&cfg, generations, initial, task, |s| {
        println!(
            "gen {:4}  best {:8.3}  mean {:8.3}  worst {:8.3}  rate {:.4}  synapses {:7.0}  neurons {:5.0}  diversity {:7.1}",
            s.generation, s.best, s.mean, s.worst, s.mean_firing_rate, s.mean_synapses, s.mean_neurons, s.diversity
        );
    });
    println!("best genome saved to {}", best_genome_path(name).display());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::{INPUT_NEURONS, OUTPUT_NEURONS};

    /// Toy task: reward driving the first output while the first input is on.
    fn toy(sim: &mut Simulation, _seed: u64) -> f32 {
        let mut inputs = [0.0; INPUT_NEURONS];
        inputs[0] = 1.0;
        let mut total = 0.0;
        for _ in 0..300 {
            sim.step(&inputs, 0.0);
            total += sim.outputs()[0];
        }
        let _ = OUTPUT_NEURONS;
        total / 300.0
    }

    #[test]
    fn evolution_runs_and_reports() {
        let cfg = EvoConfig { population: 6, elites: 1, episodes: 1, threads: 2, ..Default::default() };
        let (best, hist) = evolve(&cfg, 2, None, toy, |_| {});
        assert_eq!(hist.len(), 2);
        assert!(!best.synapses.is_empty());
        assert!(hist[0].best >= hist[0].worst);
    }
}
