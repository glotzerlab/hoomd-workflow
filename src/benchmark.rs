use std::{path::Path, time::Instant};

use anyhow::Context;
use hoomd_simulation::Simulation;
use log::{debug, info};

use crate::simulate::get_model;

pub fn benchmark_one(
    directory: &Path,
    warmup_time: f64,
    benchmark_time: f64,
) -> anyhow::Result<()> {
    let (mut model, _) = get_model(directory)
        .with_context(|| format!("error initializing model in `{}`", directory.display()))?;

    debug!("Warming up...");
    let warmup = Instant::now();
    while warmup.elapsed().as_secs_f64() < warmup_time {
        if model.step().is_multiple_of(1_000) {
            debug!("Step {}", model.step(),);
        }
        model.advance()?;
    }
    model.clear_log_counts();

    debug!("Benchmarking...");
    let start_step = model.step();
    let benchmark = Instant::now();
    while benchmark.elapsed().as_secs_f64() < benchmark_time {
        if model.step().is_multiple_of(1_000) {
            debug!("Step {}", model.step(),);
        }
        model.advance()?;
    }
    let benchmark_seconds = benchmark.elapsed().as_secs_f64();
    let end_step = model.step();
    let count = model.translate_log_count;

    info!(
        "steps/s: {}",
        (end_step - start_step) as f64 / benchmark_seconds
    );
    info!(
        "trial moves/s: {}",
        count.total() as f64 / benchmark_seconds
    );

    Ok(())
}
