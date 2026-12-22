//! What a run measures, beside what it scores (specs/108 FR-052 to
//! FR-056): for each chat, how much the gateway added before the turn,
//! how long starting it took, the prompt's tokens, its seconds and
//! calls; for the run, each container's memory and CPU while the tasks
//! ran. Numbers only, for comparing two runs: nothing here passes or
//! fails a run (the owner, 2026-12-22: "I don't need checks for now,
//! just the ability to measure for comparisons sake").
//!
//! Everything comes from the gateway's answers, the model server's
//! `usage` and Docker's own counters, never from the model's words.

use crate::host::compose::ContainerStats;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Bump whenever the bench's cases or measures change; runs of two
/// versions are compared with a note.
pub const BENCH_VERSION: u32 = 1;

/// How often each container is sampled.
pub const EVERY: Duration = Duration::from_secs(1);

/// The service name the sampler gives the sum of every container.
pub const ALL: &str = "(all)";

/// One chat of a task: what the person saw take time, and what the
/// model was given.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ChatMeasure {
    /// Characters the gateway added before the turn (the profile, what
    /// recall found, …), as the relay would put them.
    pub pre_chars: usize,
    /// Milliseconds to start the chat and assemble those notes.
    pub start_ms: u64,
    /// The first model call's prompt tokens, as the model server
    /// reported them, if it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_tokens: Option<u64>,
    /// The chat's seconds, model and tools together.
    pub seconds: f64,
    /// The chat's tool calls.
    pub calls: u32,
}

/// One container's memory and CPU over a run.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ContainerUse {
    pub service: String,
    pub mem_peak_mb: f64,
    pub mem_median_mb: f64,
    /// CPU time, from each sample's percent over the sampling interval.
    pub cpu_seconds: f64,
    pub samples: u32,
}

/// How much the eval person's memory takes, however it is kept.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct StoreSize {
    pub bytes: u64,
    pub items: u64,
}

/// A run's measures as a whole.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RunMeasures {
    pub bench_version: u32,
    /// The operator's own name for the run (`sesh eval --label main`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The gateway image the run measured, by id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gateway_image: Option<String>,
    /// The eval stack's containers while the tasks ran, and [`ALL`].
    #[serde(default)]
    pub resources: Vec<ContainerUse>,
    /// The household stack's containers before the run, if it was up.
    #[serde(default)]
    pub household_idle: Vec<ContainerUse>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<StoreSize>,
}

const MB: f64 = 1024.0 * 1024.0;

/// Folds samples into each container's use, and the sum of all.
#[derive(Debug, Default)]
pub struct Usage {
    every_secs: f64,
    by: BTreeMap<String, Vec<(u64, f64)>>,
}

impl Usage {
    pub fn new(every: Duration) -> Usage {
        Usage {
            every_secs: every.as_secs_f64(),
            by: BTreeMap::new(),
        }
    }

    /// One moment's stats: each container's, and their sum as [`ALL`].
    pub fn add(&mut self, stats: &[ContainerStats]) {
        if stats.is_empty() {
            return;
        }
        let mut mem = 0;
        let mut cpu = 0.0;
        for s in stats {
            mem += s.mem_bytes;
            cpu += s.cpu_percent;
            self.by
                .entry(s.service.clone())
                .or_default()
                .push((s.mem_bytes, s.cpu_percent));
        }
        self.by.entry(ALL.to_string()).or_default().push((mem, cpu));
    }

    /// Each container's use, then [`ALL`] last.
    pub fn summary(&self) -> Vec<ContainerUse> {
        let mut out: Vec<ContainerUse> = self
            .by
            .iter()
            .map(|(service, samples)| {
                let mems: Vec<f64> = samples.iter().map(|(m, _)| *m as f64 / MB).collect();
                ContainerUse {
                    service: service.clone(),
                    mem_peak_mb: round1(mems.iter().cloned().fold(0.0, f64::max)),
                    mem_median_mb: round1(median(&mems).unwrap_or(0.0)),
                    cpu_seconds: round1(
                        samples.iter().map(|(_, c)| c / 100.0).sum::<f64>() * self.every_secs,
                    ),
                    samples: samples.len() as u32,
                }
            })
            .collect();
        out.sort_by_key(|u| u.service == ALL);
        out
    }
}

/// Samples containers on a thread of its own until [`Sampler::finish`]
/// (or it is dropped). A failed sample is skipped: a measure is never a
/// reason for a run to stop.
pub struct Sampler {
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<Usage>>,
}

impl Sampler {
    pub fn start<F>(every: Duration, stats: F) -> Sampler
    where
        F: Fn() -> anyhow::Result<Vec<ContainerStats>> + Send + 'static,
    {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let handle = std::thread::spawn(move || {
            let mut usage = Usage::new(every);
            while !stopped.load(Ordering::SeqCst) {
                let began = std::time::Instant::now();
                if let Ok(s) = stats() {
                    usage.add(&s);
                }
                // Sleep the rest of the interval, a little at a time, so
                // finishing doesn't wait a whole interval.
                while began.elapsed() < every && !stopped.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(10).min(every));
                }
            }
            usage
        });
        Sampler {
            stop,
            handle: Some(handle),
        }
    }

    pub fn finish(mut self) -> Vec<ContainerUse> {
        self.stop.store(true, Ordering::SeqCst);
        self.handle
            .take()
            .and_then(|h| h.join().ok())
            .map(|u| u.summary())
            .unwrap_or_default()
    }
}

impl Drop for Sampler {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// One snapshot as use: each container's memory now.
pub fn snapshot(stats: &[ContainerStats]) -> Vec<ContainerUse> {
    let mut u = Usage::new(Duration::ZERO);
    u.add(stats);
    u.summary()
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

pub fn median(xs: &[f64]) -> Option<f64> {
    percentile(xs, 50.0)
}

/// The nearest-rank percentile.
pub fn percentile(xs: &[f64], p: f64) -> Option<f64> {
    if xs.is_empty() {
        return None;
    }
    let mut v = xs.to_vec();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let rank = ((p / 100.0) * v.len() as f64).ceil().max(1.0) as usize;
    Some(v[rank.min(v.len()) - 1])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stat(service: &str, mb: u64, cpu: f64) -> ContainerStats {
        ContainerStats {
            service: service.into(),
            mem_bytes: mb * 1024 * 1024,
            cpu_percent: cpu,
        }
    }

    #[test]
    fn usage_keeps_each_containers_peak_median_and_cpu_and_their_sum() {
        let mut u = Usage::new(Duration::from_secs(1));
        u.add(&[stat("gateway", 100, 50.0), stat("postgres", 40, 10.0)]);
        u.add(&[stat("gateway", 140, 100.0), stat("postgres", 40, 10.0)]);
        u.add(&[stat("gateway", 120, 0.0), stat("postgres", 60, 0.0)]);
        u.add(&[]);
        let s = u.summary();
        let by = |n: &str| s.iter().find(|c| c.service == n).unwrap().clone();
        assert_eq!(s.last().unwrap().service, ALL, "the sum comes last");
        let g = by("gateway");
        assert_eq!(
            (g.mem_peak_mb, g.mem_median_mb, g.cpu_seconds, g.samples),
            (140.0, 120.0, 1.5, 3)
        );
        let all = by(ALL);
        assert_eq!(
            (all.mem_peak_mb, all.mem_median_mb, all.cpu_seconds),
            (180.0, 180.0, 1.7),
            "the peak of the sums (180), not the sum of the peaks (200)"
        );
    }

    #[test]
    fn the_bench_samples_each_containers_memory_and_cpu_while_it_runs() {
        let calls = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let seen = calls.clone();
        let sampler = Sampler::start(Duration::from_millis(20), move || {
            let n = seen.fetch_add(1, Ordering::SeqCst) as u64;
            if n == 1 {
                anyhow::bail!("docker didn't answer");
            }
            Ok(vec![stat("gateway", 100 + n, 5.0)])
        });
        std::thread::sleep(Duration::from_millis(150));
        let use_ = sampler.finish();
        let n = calls.load(Ordering::SeqCst);
        assert!(n >= 3, "sampled while the work ran ({n})");
        let g = use_.iter().find(|c| c.service == "gateway").unwrap();
        assert_eq!(g.samples, n - 1, "a failed sample is skipped");
        assert!(g.mem_peak_mb > 100.0);
        let after = calls.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(calls.load(Ordering::SeqCst), after, "finish stops it");
    }

    #[test]
    fn percentiles_are_nearest_rank() {
        let xs = [5.0, 1.0, 3.0, 2.0, 4.0];
        assert_eq!(median(&xs), Some(3.0));
        assert_eq!(percentile(&xs, 95.0), Some(5.0));
        assert_eq!(median(&[]), None);
        assert_eq!(median(&[7.0, 1.0]), Some(1.0));
    }
}
