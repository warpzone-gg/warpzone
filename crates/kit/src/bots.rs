//! Bots: ratings from self-play, a bot registry, difficulty ladders and a
//! parallel headless match runner (warpzone-game.md §3 "Bots and bot
//! training").
//!
//! * [`Rating`] / [`RatingBook`]: OpenSkill (Weng–Lin Plackett–Luce) ratings,
//!   any number of teams and players per team, ties; persisted as JSON.
//! * [`BotRegistry`]: the game's bots (id, name, parameters) as JSON.
//! * [`Ladder`]: named difficulty levels picked from the rated bots — what
//!   the game offers as "AI level" ([`crate::seats::Control::Ai`]).
//! * [`HeadlessMatch`] + [`run_matches`]: the game runs one match without
//!   window or sound as fast as it can; the runner spreads many over threads.
//!   Every match has its own seed ([`seed_for`]) and results come back in
//!   schedule order, so a training run is reproducible from its base seed
//!   whatever the thread count.
//! * [`SelfPlay`]: schedules rounds of matches between the registered bots
//!   and feeds the results into the ratings.
//!
//! ```
//! use warpzone_kit::bots::*;
//! struct Coin;
//! impl HeadlessMatch for Coin {
//!     fn run(&mut self, spec: &MatchSpec) -> MatchOutcome {
//!         // A real game simulates here; this one flips a seeded coin.
//!         let mut rng = SplitMix64::new(spec.seed);
//!         let first_wins = spec.bots[0] == "strong" || rng.next_u64() % 4 == 0;
//!         MatchOutcome::ranked(if first_wins { vec![0, 1] } else { vec![1, 0] })
//!     }
//! }
//! let bots = vec!["strong".to_string(), "weak".to_string()];
//! let mut book = RatingBook::default();
//! let plan = SelfPlay { base_seed: 7, seats: 2, scenarios: vec!["arena".into()], teams: None };
//! for round in 0..5 {
//!     let specs = plan.schedule(round, &bots, &book, 32);
//!     let outcomes = run_matches(&specs, 4, |_| Coin);
//!     book.record_all(&specs, &outcomes);
//! }
//! assert!(book.get("strong").ordinal() > book.get("weak").ordinal());
//! ```

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

/// OpenSkill defaults (the same as openskill.py / openskill.js).
pub const MU: f64 = 25.0;
pub const SIGMA: f64 = 25.0 / 3.0;
pub const BETA: f64 = SIGMA / 2.0;
pub const KAPPA: f64 = 0.0001;
/// Additive dynamics: keeps sigma from collapsing, so ratings keep moving
/// when a bot changes.
pub const TAU: f64 = 25.0 / 300.0;

/// A skill estimate: mean and uncertainty.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rating {
    pub mu: f64,
    pub sigma: f64,
}

impl Default for Rating {
    fn default() -> Self {
        Rating { mu: MU, sigma: SIGMA }
    }
}

impl Rating {
    /// Conservative skill (mu − 3σ): what ladders sort by.
    pub fn ordinal(&self) -> f64 {
        self.mu - 3.0 * self.sigma
    }

    /// The same value on a familiar Elo-like scale (1500 ≈ a new bot's mean).
    pub fn display(&self) -> i64 {
        (1500.0 + (self.ordinal()) * 40.0).round() as i64
    }
}

/// Model parameters (the defaults are openskill's).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Model {
    /// Performance noise per player.
    pub beta: f64,
    /// Lower bound of the variance shrink factor.
    pub kappa: f64,
    /// Additive dynamics before each update (0 = none).
    pub tau: f64,
}

impl Default for Model {
    fn default() -> Self {
        Model { beta: BETA, kappa: KAPPA, tau: TAU }
    }
}

/// Update the ratings of `teams` after one match. `ranks[i]` is team `i`'s
/// place (0 = first; equal ranks = tie). Returns the new ratings, same shape.
pub fn rate(teams: &[Vec<Rating>], ranks: &[u32]) -> Vec<Vec<Rating>> {
    rate_with(&Model::default(), teams, ranks)
}

/// [`rate`] with other model parameters (e.g. `tau: 0.0` to match ratings
/// computed without dynamics).
pub fn rate_with(model: &Model, teams: &[Vec<Rating>], ranks: &[u32]) -> Vec<Vec<Rating>> {
    assert_eq!(teams.len(), ranks.len(), "one rank per team");
    let (beta, kappa, tau) = (model.beta, model.kappa, model.tau);
    // Dynamics first (tau), as openskill does.
    let teams: Vec<Vec<Rating>> =
        teams.iter().map(|t| t.iter().map(|r| Rating { mu: r.mu, sigma: (r.sigma * r.sigma + tau * tau).sqrt() }).collect()).collect();
    let k = teams.len();
    if k < 2 {
        return teams;
    }
    let mu: Vec<f64> = teams.iter().map(|t| t.iter().map(|r| r.mu).sum()).collect();
    let s2: Vec<f64> = teams.iter().map(|t| t.iter().map(|r| r.sigma * r.sigma).sum()).collect();
    let c = s2.iter().map(|s| s + beta * beta).sum::<f64>().sqrt();
    let e: Vec<f64> = mu.iter().map(|m| (m / c).exp()).collect();
    // sum_q[q]: exp of every team placed at q's rank or worse; a[q]: teams tied with q.
    let sum_q: Vec<f64> = (0..k).map(|q| (0..k).filter(|i| ranks[*i] >= ranks[q]).map(|i| e[i]).sum()).collect();
    let a: Vec<f64> = (0..k).map(|q| (0..k).filter(|i| ranks[*i] == ranks[q]).count() as f64).collect();
    let mut out = Vec::with_capacity(k);
    for i in 0..k {
        let (mut omega, mut delta) = (0.0, 0.0);
        for q in 0..k {
            if ranks[q] > ranks[i] {
                continue;
            }
            let quotient = e[i] / sum_q[q];
            if q == i {
                omega += (1.0 - quotient) / a[q];
            } else {
                omega -= quotient / a[q];
            }
            delta += quotient * (1.0 - quotient) / a[q];
        }
        let gamma = s2[i].sqrt() / c;
        omega *= s2[i] / c;
        delta *= gamma * s2[i] / (c * c);
        out.push(
            teams[i]
                .iter()
                .map(|r| {
                    let v = r.sigma * r.sigma;
                    Rating { mu: r.mu + v / s2[i] * omega, sigma: (v * (1.0 - v / s2[i] * delta).max(kappa)).sqrt() }
                })
                .collect(),
        );
    }
    out
}

/// Probability that team `a` beats team `b` (for matchmaking and reports).
pub fn win_probability(a: &[Rating], b: &[Rating]) -> f64 {
    let mu_a: f64 = a.iter().map(|r| r.mu).sum();
    let mu_b: f64 = b.iter().map(|r| r.mu).sum();
    let var: f64 = a.iter().chain(b).map(|r| r.sigma * r.sigma).sum::<f64>() + (a.len() + b.len()) as f64 * BETA * BETA;
    phi((mu_a - mu_b) / var.sqrt())
}

/// Standard normal CDF (Abramowitz–Stegun 7.1.26 erf, |error| < 1.5e-7).
fn phi(x: f64) -> f64 {
    let z = x / std::f64::consts::SQRT_2;
    let t = 1.0 / (1.0 + 0.327_591_1 * z.abs());
    let y = 1.0 - (((((1.061_405_429 * t - 1.453_152_027) * t) + 1.421_413_741) * t - 0.284_496_736) * t + 0.254_829_592) * t * (-z * z).exp();
    let erf = if z >= 0.0 { y } else { -y };
    0.5 * (1.0 + erf)
}

/// A rated bot in the book.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BookEntry {
    #[serde(flatten)]
    pub rating: Rating,
    pub games: u64,
}

/// Ratings of every bot, persisted as JSON (`bots/ratings.json` in the
/// game's repository or data directory).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RatingBook {
    pub ratings: BTreeMap<String, BookEntry>,
    /// Matches recorded.
    pub matches: u64,
}

impl RatingBook {
    pub fn load(path: &Path) -> crate::Result<RatingBook> {
        match std::fs::read(path) {
            Ok(b) => Ok(serde_json::from_slice(&b)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(RatingBook::default()),
            Err(e) => Err(e.into()),
        }
    }

    pub fn save(&self, path: &Path) -> crate::Result<()> {
        warpzone_core::paths::write_atomic(path, &serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }

    /// The bot's rating (the default for a bot never rated).
    pub fn get(&self, bot: &str) -> Rating {
        self.ratings.get(bot).map(|e| e.rating).unwrap_or_default()
    }

    pub fn games(&self, bot: &str) -> u64 {
        self.ratings.get(bot).map(|e| e.games).unwrap_or(0)
    }

    /// Record a match: `teams[i]` are the bot ids of team `i`, `ranks[i]` its place.
    pub fn record<S: AsRef<str>>(&mut self, teams: &[Vec<S>], ranks: &[u32]) {
        let before: Vec<Vec<Rating>> = teams.iter().map(|t| t.iter().map(|b| self.get(b.as_ref())).collect()).collect();
        let after = rate(&before, ranks);
        for (t, rs) in teams.iter().zip(after) {
            for (b, r) in t.iter().zip(rs) {
                let e = self.ratings.entry(b.as_ref().to_string()).or_insert(BookEntry { rating: Rating::default(), games: 0 });
                e.rating = r;
                e.games += 1;
            }
        }
        self.matches += 1;
    }

    /// Record a scheduled match and its outcome (seats grouped by team).
    pub fn record_outcome(&mut self, spec: &MatchSpec, outcome: &MatchOutcome) {
        if outcome.ranks.len() != spec.bots.len() || spec.bots.is_empty() {
            return; // aborted or malformed: not rated
        }
        let mut teams: BTreeMap<u32, (Vec<&str>, u32)> = BTreeMap::new();
        for (seat, bot) in spec.bots.iter().enumerate() {
            let team = spec.team_of(seat);
            let e = teams.entry(team).or_insert((Vec::new(), u32::MAX));
            e.0.push(bot);
            e.1 = e.1.min(outcome.ranks[seat]);
        }
        let (members, ranks): (Vec<Vec<&str>>, Vec<u32>) = teams.into_values().unzip();
        self.record(&members, &ranks);
    }

    /// Record a batch in schedule order (deterministic).
    pub fn record_all(&mut self, specs: &[MatchSpec], outcomes: &[MatchOutcome]) {
        for (s, o) in specs.iter().zip(outcomes) {
            self.record_outcome(s, o);
        }
    }

    /// Bots by ordinal, best first.
    pub fn leaderboard(&self) -> Vec<(String, BookEntry)> {
        let mut v: Vec<(String, BookEntry)> = self.ratings.iter().map(|(k, e)| (k.clone(), *e)).collect();
        v.sort_by(|a, b| b.1.rating.ordinal().total_cmp(&a.1.rating.ordinal()).then(a.0.cmp(&b.0)));
        v
    }
}

/// One bot of the game.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BotInfo {
    /// Stable id (`aggro-3`), the key in the [`RatingBook`].
    pub id: String,
    /// Shown to players ("Aggressive").
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Game-defined parameters (weights, search depth, reaction time...).
    #[serde(default)]
    pub params: Value,
    /// The bot it was derived from (training lineage).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// Not offered to players (experiments).
    #[serde(default)]
    pub hidden: bool,
}

/// The game's bots: `bots/registry.json`.
///
/// ```json
/// { "bots": [ { "id": "aggro-3", "name": "Aggressive", "params": { "reaction_ms": 180 } } ] }
/// ```
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BotRegistry {
    pub bots: Vec<BotInfo>,
}

impl BotRegistry {
    pub fn load(path: &Path) -> crate::Result<BotRegistry> {
        Ok(serde_json::from_slice(&std::fs::read(path)?)?)
    }

    pub fn from_json(text: &str) -> crate::Result<BotRegistry> {
        Ok(serde_json::from_str(text)?)
    }

    pub fn save(&self, path: &Path) -> crate::Result<()> {
        warpzone_core::paths::write_atomic(path, &serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&BotInfo> {
        self.bots.iter().find(|b| b.id == id)
    }

    pub fn ids(&self) -> Vec<String> {
        self.bots.iter().map(|b| b.id.clone()).collect()
    }
}

/// A difficulty level players pick.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LadderLevel {
    /// 0 = easiest; the `level` of [`crate::seats::Control::Ai`].
    pub level: u16,
    /// "Easy", "Hard", ...
    pub name: String,
    pub bot: String,
    /// Rating shown next to it ([`Rating::display`]).
    pub rating: i64,
}

/// Difficulty levels from the rated bots.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ladder {
    pub levels: Vec<LadderLevel>,
}

/// Default level names, easiest first. To show one, see [`level_text`].
pub const LEVEL_NAMES: [&str; 7] = ["Beginner", "Easy", "Normal", "Tricky", "Hard", "Expert", "Master"];

/// A default level's name in the player's language.
pub fn level_text(level: usize) -> String {
    const IDS: [&str; 7] = ["wz-bot-beginner", "wz-bot-easy", "wz-bot-normal", "wz-bot-tricky", "wz-bot-hard", "wz-bot-expert", "wz-bot-master"];
    crate::i18n::text(IDS[level.min(IDS.len() - 1)])
}

impl Ladder {
    /// Pick `names.len()` bots spread evenly over the rated range (by
    /// ordinal; hidden and unrated bots are left out, and a bot is used once).
    pub fn build(registry: &BotRegistry, book: &RatingBook, names: &[&str]) -> Ladder {
        let mut rated: Vec<(&BotInfo, Rating)> = registry.bots.iter().filter(|b| !b.hidden && book.games(&b.id) > 0).map(|b| (b, book.get(&b.id))).collect();
        rated.sort_by(|a, b| a.1.ordinal().total_cmp(&b.1.ordinal()).then(a.0.id.cmp(&b.0.id)));
        let n = names.len().min(rated.len());
        let mut levels = Vec::new();
        for (i, name) in names.iter().enumerate().take(n) {
            let idx = if n == 1 { rated.len() - 1 } else { (i * (rated.len() - 1) + (n - 1) / 2) / (n - 1) };
            let (bot, r) = rated[idx];
            levels.push(LadderLevel { level: i as u16, name: name.to_string(), bot: bot.id.clone(), rating: r.display() });
        }
        Ladder { levels }
    }

    pub fn bot_for(&self, level: u16) -> Option<&str> {
        self.levels.iter().find(|l| l.level == level).map(|l| l.bot.as_str())
    }

    pub fn name_of(&self, level: u16) -> Option<&str> {
        self.levels.iter().find(|l| l.level == level).map(|l| l.name.as_str())
    }
}

// ------------------------------------------------------------------ matches

/// SplitMix64: a tiny, fast, well-mixed deterministic generator for seeds
/// and scheduling (same numbers on every platform).
#[derive(Clone, Debug)]
pub struct SplitMix64(pub u64);

impl SplitMix64 {
    pub fn new(seed: u64) -> SplitMix64 {
        SplitMix64(seed)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// Uniform in `0..n` (n > 0).
    pub fn below(&mut self, n: u64) -> u64 {
        ((self.next_u64() as u128 * n as u128) >> 64) as u64
    }
}

/// The seed of match `index` of a run with `base` seed.
pub fn seed_for(base: u64, index: u64) -> u64 {
    SplitMix64::new(base ^ index.wrapping_mul(0xd1b5_4a32_d192_ed03)).next_u64()
}

/// One headless match to play.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchSpec {
    /// Position in the schedule.
    pub index: u64,
    pub seed: u64,
    /// Bot id per seat.
    pub bots: Vec<String>,
    /// Team per seat (empty = every seat its own team).
    #[serde(default)]
    pub teams: Vec<u32>,
    /// Game-defined: mode, map, items ("versus/sacred-ground").
    pub scenario: String,
}

impl MatchSpec {
    pub fn team_of(&self, seat: usize) -> u32 {
        self.teams.get(seat).copied().unwrap_or(seat as u32)
    }
}

/// How a match ended.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MatchOutcome {
    /// Place per seat (0 = first; equal = tie). Empty = aborted, not rated.
    pub ranks: Vec<u32>,
    /// Simulated frames (for speed reports).
    #[serde(default)]
    pub frames: u64,
    /// Anything the game wants to aggregate (kills, rounds, cards picked).
    #[serde(default)]
    pub stats: BTreeMap<String, f64>,
}

impl MatchOutcome {
    pub fn ranked(ranks: Vec<u32>) -> MatchOutcome {
        MatchOutcome { ranks, ..Default::default() }
    }
}

/// A game's headless match: no window, no audio, no frame pacing, fully
/// determined by the spec (bots, scenario, seed). One instance per worker
/// thread, reused for many matches.
pub trait HeadlessMatch {
    fn run(&mut self, spec: &MatchSpec) -> MatchOutcome;
}

/// Run every spec on `threads` worker threads (0 = all cores); `make(worker)`
/// builds each worker's [`HeadlessMatch`] (load assets once there).
/// Outcomes come back in spec order.
pub fn run_matches<M, F>(specs: &[MatchSpec], threads: usize, make: F) -> Vec<MatchOutcome>
where
    M: HeadlessMatch,
    F: Fn(usize) -> M + Sync,
{
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let threads = if threads == 0 { std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) } else { threads }.min(specs.len()).max(1);
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<MatchOutcome>>> = Mutex::new(vec![None; specs.len()]);
    std::thread::scope(|s| {
        for w in 0..threads {
            let (next, results, make) = (&next, &results, &make);
            s.spawn(move || {
                let mut game = make(w);
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= specs.len() {
                        break;
                    }
                    let out = game.run(&specs[i]);
                    results.lock().unwrap_or_else(|e| e.into_inner())[i] = Some(out);
                }
            });
        }
    });
    results.into_inner().unwrap_or_else(|e| e.into_inner()).into_iter().map(|o| o.unwrap_or_default()).collect()
}

/// Self-play scheduling: which bots meet, where, with which seeds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelfPlay {
    pub base_seed: u64,
    /// Seats per match.
    pub seats: usize,
    /// Scenarios to cycle through (modes × maps × items: the cross-section).
    pub scenarios: Vec<String>,
    /// Team per seat (`None` = free for all).
    pub teams: Option<Vec<u32>>,
}

impl SelfPlay {
    /// `count` matches for `round`. Seat 0 goes to the least-played bots
    /// (so new bots get rated quickly); the other seats are drawn among
    /// three random candidates preferring a close rating (informative
    /// matches), and scenarios cycle so every one is covered. Deterministic.
    pub fn schedule(&self, round: u64, bots: &[String], book: &RatingBook, count: usize) -> Vec<MatchSpec> {
        if bots.is_empty() || self.seats == 0 {
            return Vec::new();
        }
        let mut rng = SplitMix64::new(seed_for(self.base_seed, round.wrapping_mul(0x1000_0001)));
        let mut games: BTreeMap<&str, u64> = bots.iter().map(|b| (b.as_str(), book.games(b))).collect();
        let mut out = Vec::with_capacity(count);
        for m in 0..count {
            let index = round * count as u64 + m as u64;
            let min = games.values().copied().min().unwrap_or(0);
            let fresh: Vec<&str> = bots.iter().map(|b| b.as_str()).filter(|b| games[b] == min).collect();
            let first = fresh[rng.below(fresh.len() as u64) as usize];
            let mut seat_bots = vec![first.to_string()];
            let anchor = book.get(first).ordinal();
            while seat_bots.len() < self.seats {
                // A bot meets itself only when there are fewer bots than seats.
                let pool: Vec<&str> = bots.iter().map(|b| b.as_str()).filter(|b| bots.len() < self.seats || !seat_bots.iter().any(|s| s == b)).collect();
                let mut best: Option<&str> = None;
                for _ in 0..3 {
                    let c = pool[rng.below(pool.len() as u64) as usize];
                    let better = best.is_none_or(|b| (book.get(c).ordinal() - anchor).abs() < (book.get(b).ordinal() - anchor).abs());
                    if better {
                        best = Some(c);
                    }
                }
                seat_bots.push(best.expect("three draws").to_string());
            }
            // Shuffle seats so no bot always plays from the same spawn.
            for i in (1..seat_bots.len()).rev() {
                let j = rng.below(i as u64 + 1) as usize;
                seat_bots.swap(i, j);
            }
            for b in &seat_bots {
                *games.get_mut(b.as_str()).expect("known bot") += 1;
            }
            let scenario = self.scenarios.get(index as usize % self.scenarios.len().max(1)).cloned().unwrap_or_default();
            out.push(MatchSpec { index, seed: seed_for(self.base_seed, index), bots: seat_bots, teams: self.teams.clone().unwrap_or_default(), scenario });
        }
        out
    }
}

/// What a training run did ([`SelfPlay::train`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrainReport {
    pub matches: u64,
    /// Matches that ended without a result (not rated).
    pub aborted: u64,
    pub frames: u64,
    /// Sums of every [`MatchOutcome::stats`] key.
    pub stats: BTreeMap<String, f64>,
    /// Wall-clock time, for the speed report only (never fed back).
    pub seconds: f64,
}

impl TrainReport {
    /// Simulated frames per wall-clock second over all threads.
    pub fn frames_per_second(&self) -> f64 {
        if self.seconds > 0.0 { self.frames as f64 / self.seconds } else { 0.0 }
    }
}

impl SelfPlay {
    /// Self-play: `rounds` rounds of `per_round` matches on `threads`
    /// threads, ratings updated after each round (so pairings follow the
    /// ratings). Same `base_seed`, bots and game → same book.
    pub fn train<M, F>(&self, book: &mut RatingBook, bots: &[String], rounds: std::ops::Range<u64>, per_round: usize, threads: usize, make: F) -> TrainReport
    where
        M: HeadlessMatch,
        F: Fn(usize) -> M + Sync,
    {
        let start = std::time::Instant::now();
        let mut report = TrainReport::default();
        for round in rounds {
            let specs = self.schedule(round, bots, book, per_round);
            let outcomes = run_matches(&specs, threads, &make);
            book.record_all(&specs, &outcomes);
            for o in &outcomes {
                report.matches += 1;
                report.aborted += o.ranks.is_empty() as u64;
                report.frames += o.frames;
                for (k, v) in &o.stats {
                    *report.stats.entry(k.clone()).or_insert(0.0) += v;
                }
            }
        }
        report.seconds = start.elapsed().as_secs_f64();
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_player_update_matches_openskill() {
        // openskill's README example (Plackett-Luce, defaults, 1 vs 1, first wins):
        // winner mu 27.635, sigma 8.066; loser mu 22.365, sigma 8.066.
        let out = rate(&[vec![Rating::default()], vec![Rating::default()]], &[0, 1]);
        assert!((out[0][0].mu - 27.6354).abs() < 1e-3, "{:?}", out);
        assert!((out[1][0].mu - 22.3646).abs() < 1e-3, "{:?}", out);
        assert!((out[0][0].sigma - 8.0659).abs() < 1e-3, "{:?}", out);
        assert!((out[0][0].sigma - out[1][0].sigma).abs() < 1e-9);
        let no_tau = rate_with(&Model { tau: 0.0, ..Default::default() }, &[vec![Rating::default()], vec![Rating::default()]], &[0, 1]);
        assert!(no_tau[0][0].sigma < out[0][0].sigma);
    }

    #[test]
    fn ties_and_teams() {
        let out = rate(&[vec![Rating::default()], vec![Rating::default()]], &[0, 0]);
        assert!((out[0][0].mu - MU).abs() < 1e-9 && (out[1][0].mu - MU).abs() < 1e-9, "a tie between equals changes no mean");
        assert!(out[0][0].sigma < SIGMA);
        let out = rate(&[vec![Rating::default(), Rating::default()], vec![Rating::default()]], &[1, 0]);
        assert!(out[1][0].mu > MU && out[0][0].mu < MU && out[0][1].mu < MU);
        let four = rate(&vec![vec![Rating::default()]; 4], &[0, 1, 2, 3]);
        assert!(four[0][0].mu > four[1][0].mu && four[1][0].mu > four[2][0].mu && four[2][0].mu > four[3][0].mu);
    }

    #[test]
    fn probability() {
        let p = win_probability(&[Rating::default()], &[Rating::default()]);
        assert!((p - 0.5).abs() < 1e-6);
        let strong = Rating { mu: 35.0, sigma: 2.0 };
        assert!(win_probability(&[strong], &[Rating::default()]) > 0.8);
        assert!((phi(1.0) - 0.841_344_7).abs() < 1e-6);
    }

    struct Fixed;
    impl HeadlessMatch for Fixed {
        fn run(&mut self, spec: &MatchSpec) -> MatchOutcome {
            // Strength by name; the seed adds upsets.
            let strength = |b: &str| b.trim_start_matches('b').parse::<u64>().unwrap() * 10;
            let mut rng = SplitMix64::new(spec.seed);
            let scores: Vec<u64> = spec.bots.iter().map(|b| strength(b) + rng.below(25)).collect();
            let ranks = scores.iter().map(|s| scores.iter().filter(|o| *o > s).count() as u32).collect();
            MatchOutcome { ranks, frames: 60, ..Default::default() }
        }
    }

    #[test]
    fn self_play_is_reproducible_and_orders_bots() {
        let bots: Vec<String> = (0..6).map(|i| format!("b{i}")).collect();
        let plan = SelfPlay { base_seed: 42, seats: 3, scenarios: vec!["a".into(), "b".into()], teams: None };
        let train = |threads: usize| {
            let mut book = RatingBook::default();
            for round in 0..6 {
                let specs = plan.schedule(round, &bots, &book, 40);
                let outs = run_matches(&specs, threads, |_| Fixed);
                book.record_all(&specs, &outs);
            }
            book
        };
        let one = train(1);
        let many = train(8);
        let mut via_train = RatingBook::default();
        let report = plan.train(&mut via_train, &bots, 0..6, 40, 3, |_| Fixed);
        assert_eq!(via_train, one, "train() is the same loop");
        assert_eq!((report.matches, report.aborted, report.frames), (240, 0, 240 * 60));
        assert_eq!(one, many, "thread count does not change the result");
        let board: Vec<String> = one.leaderboard().into_iter().map(|(b, _)| b).collect();
        assert_eq!(board.first().map(String::as_str), Some("b5"));
        assert_eq!(board.last().map(String::as_str), Some("b0"));
        let registry = BotRegistry {
            bots: bots
                .iter()
                .map(|b| BotInfo { id: b.clone(), name: b.clone(), description: String::new(), params: Value::Null, parent: None, hidden: false })
                .collect(),
        };
        let ladder = Ladder::build(&registry, &one, &LEVEL_NAMES[..3]);
        assert_eq!(ladder.levels.len(), 3);
        assert_eq!(ladder.bot_for(0), Some("b0"));
        assert_eq!(ladder.bot_for(2), Some("b5"));
        assert_eq!(ladder.name_of(1), Some("Easy"));
        assert!(ladder.levels[0].rating < ladder.levels[2].rating);
    }

    #[test]
    fn schedule_covers_scenarios_and_teams() {
        let bots: Vec<String> = vec!["x".into(), "y".into()];
        let plan = SelfPlay { base_seed: 1, seats: 4, scenarios: vec!["s1".into(), "s2".into(), "s3".into()], teams: Some(vec![0, 0, 1, 1]) };
        let specs = plan.schedule(0, &bots, &RatingBook::default(), 6);
        let scen: Vec<&str> = specs.iter().map(|s| s.scenario.as_str()).collect();
        assert_eq!(scen, vec!["s1", "s2", "s3", "s1", "s2", "s3"]);
        assert_eq!(specs, plan.schedule(0, &bots, &RatingBook::default(), 6));
        let mut book = RatingBook::default();
        book.record_outcome(&specs[0], &MatchOutcome::ranked(vec![0, 0, 1, 1]));
        assert_eq!(book.matches, 1);
        book.record_outcome(&specs[0], &MatchOutcome::default());
        assert_eq!(book.matches, 1, "aborted matches are not rated");
    }

    #[test]
    fn book_and_registry_files() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("ratings.json");
        assert_eq!(RatingBook::load(&p).unwrap(), RatingBook::default());
        let mut b = RatingBook::default();
        b.record(&[vec!["a"], vec!["b"]], &[0, 1]);
        b.save(&p).unwrap();
        assert_eq!(RatingBook::load(&p).unwrap(), b);
        let r = BotRegistry::from_json(r#"{"bots":[{"id":"a","name":"Aggro","params":{"k":1}}]}"#).unwrap();
        assert_eq!(r.get("a").unwrap().params["k"], 1);
    }

    #[test]
    fn seeds_differ() {
        assert_ne!(seed_for(1, 0), seed_for(1, 1));
        assert_ne!(seed_for(1, 0), seed_for(2, 0));
        let mut r = SplitMix64::new(0);
        assert_eq!(r.next_u64(), 0xe220_a839_7b1d_cdaf);
    }
}
