use std::{
    env,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    time::Instant,
};

use anyhow::{Context, anyhow};
use hoomd_geometry::Volume;
use hoomd_gsd::hoomd::HoomdGsdFile;
use hoomd_interaction::TotalEnergy;
use hoomd_microstate::AppendMicrostate;
use hoomd_simulation::Simulation;
use hoomd_utility::data::ParquetLogger;
use log::{debug, info};
use parquet_derive::ParquetRecordWriter;

use crate::{LennardJonesModel, StatePoint};

const MODEL_FILE: &str = "model.postcard";
const TOTAL_STEPS: u64 = 100_000;
const GSD_WRITE_PERIOD: u64 = 100_000;
const LOG_WRITE_PERIOD: u64 = 1_000;
const WALL_TIME_BUFFER: f64 = 300.0;

/// Load the model saved in `directory`, or construct a new one from its state point.
///
/// The returned flag is `true` when the model was newly constructed.
pub(crate) fn get_model(directory: &Path) -> anyhow::Result<(LennardJonesModel, bool)> {
    let model_file: PathBuf = [Path::new("workspace"), directory, Path::new(MODEL_FILE)]
        .iter()
        .collect();
    match fs::read(&model_file) {
        Ok(bytes) => {
            debug!("Continuing simulation from `{}`.", model_file.display());

            let model = postcard::from_bytes(&bytes)
                .with_context(|| format!("could not read `{}`", model_file.display()))?;
            Ok((model, false))
        }
        Err(error) => match error.kind() {
            io::ErrorKind::NotFound => {
                debug!("Constructing a new simulation model.");
                let state_point: StatePoint = hoomd_workspace::state_point(directory)
                    .context("could not read state point")?
                    .ok_or(anyhow!("state point not found"))?;
                Ok((LennardJonesModel::new(state_point)?, true))
            }
            _ => Err(error).with_context(|| format!("Could not read `{MODEL_FILE}`")),
        },
    }
}

#[derive(ParquetRecordWriter)]
struct LogRecord {
    step: u64,
    wall_time: f64,
    potential_energy: f64,
    volume: f64,
    translate_acceptance: f64,
}

pub fn simulate_one(directory: &Path) -> anyhow::Result<()> {
    let start = Instant::now();
    let (mut model, is_new) = get_model(directory)
        .with_context(|| format!("error initializing model in `{}`", directory.display()))?;

    let job_directory: PathBuf = [Path::new("workspace"), directory].iter().collect();

    let trajectory_path = job_directory.join("trajectory.in-progress.gsd");
    let mut gsd_file = if is_new {
        HoomdGsdFile::create(&trajectory_path)
            .context("error creating trajectory.in-progress.gsd")?
    } else {
        HoomdGsdFile::open(&trajectory_path).context("error opening trajectory.in-progress.gsd")?
    };
    let mut parquet_logger =
        ParquetLogger::<LogRecord>::create_unique(job_directory.join("log.parquet"))
            .context("error creating `log.parquet`")?;
    let maybe_wall_time_limit = match env::var("ACTION_WALLTIME_IN_MINUTES") {
        Ok(value) => {
            let parsed_value = value
                .parse::<f64>()
                .context("error parsing ACTION_WALLTIME_IN_MINUTES")?;
            debug!("Limiting wall time to {parsed_value} minutes.");
            Some(parsed_value * 60.0)
        }
        Err(_) => None,
    };

    while model.step() < TOTAL_STEPS {
        if model.step().is_multiple_of(1_000) {
            info!(
                "Step {} / {TOTAL_STEPS} ({:.0}%)",
                model.step(),
                model.step() as f64 / TOTAL_STEPS as f64 * 100.0
            );
        }
        model.advance()?;

        if model.step().is_multiple_of(GSD_WRITE_PERIOD) {
            gsd_file
                .append_microstate(&model.microstate)
                .context("error writing frame to trajectory.in-progress.gsd")?
                .end()?;
        }

        let wall_time = start.elapsed().as_secs_f64();
        if model.step().is_multiple_of(LOG_WRITE_PERIOD) {
            let log_record = LogRecord {
                step: model.step(),
                wall_time,
                potential_energy: model.hamiltonian.total_energy(&model.microstate),
                volume: model.microstate.boundary().volume(),
                translate_acceptance: model.translate_log_count.acceptance_ratio().unwrap_or(0.0),
            };

            parquet_logger
                .log(log_record)
                .context("error writing to log.parquet")?;

            model.clear_log_counts();
        }

        if let Some(wall_time_limit) = maybe_wall_time_limit
            && wall_time + WALL_TIME_BUFFER > wall_time_limit
        {
            info!("Stopping simulation, wall time limit reached.");
            break;
        }
    }

    let out_bytes: Vec<u8> = postcard::to_stdvec(&model)?;
    let mut file =
        File::create(job_directory.join(MODEL_FILE)).context("failed to create `{MODEL_FILE}`")?;
    file.write_all(&out_bytes)
        .context("failed to write `{MODEL_FILE}`")?;

    drop(gsd_file);

    if model.step() == TOTAL_STEPS {
        info!("Simulation complete.");
        fs::rename(
            job_directory.join("trajectory.in-progress.gsd"),
            job_directory.join("trajectory.gsd"),
        )
        .context("failed to rename `trajectory.in-progress.gsd` to `trajectory.gsd`")?;
    }

    Ok(())
}
