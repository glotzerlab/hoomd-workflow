use std::path::PathBuf;

use clap::{Parser, Subcommand};
use clap_verbosity_flag::{InfoLevel, Verbosity, log::LevelFilter};
use hoomd_workflow::benchmark_one;
use hoomd_workflow::simulate_one;

#[derive(Parser)]
#[command(version, about, long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    #[command(flatten)]
    verbose: Verbosity<InfoLevel>,
}

#[derive(Subcommand)]
enum Commands {
    Simulate {
        directory: PathBuf,
    },
    Benchmark {
        directory: PathBuf,
        #[arg(long, default_value_t = 2.0)]
        warmup_time: f64,

        #[arg(long, default_value_t = 5.0)]
        benchmark_time: f64,
    },
}

fn main() -> anyhow::Result<()> {
    let options = Cli::parse();

    let log_level = match options.verbose.log_level_filter() {
        LevelFilter::Off => "off",
        LevelFilter::Error => "error",
        LevelFilter::Warn => "warn",

        LevelFilter::Info => "info",
        LevelFilter::Debug => "debug",
        LevelFilter::Trace => "trace",
    };

    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(log_level))
        .format_timestamp(None)
        .init();

    match &options.command {
        Commands::Simulate { directory } => simulate_one(directory)?,
        Commands::Benchmark {
            directory,
            warmup_time,
            benchmark_time,
        } => benchmark_one(directory, *warmup_time, *benchmark_time)?,
    }

    Ok(())
}
