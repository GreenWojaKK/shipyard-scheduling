use anyhow::{Context, Result};
use clap::Parser;
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    path::PathBuf,
};
use yard::{
    selector::{Portfolio, Strategy},
    CpSat, Options,
};

#[derive(Parser)]
#[command(version, about = "Schedule blocks in assembly bays",
    after_long_help = concat!("Simulated annealing adapted from tishii24/ogc2026.\n", include_str!("search/annealing/LICENSE")))]
struct Args {
    instance: PathBuf,
    #[cfg(feature = "l2o")]
    /// Write a stratified sample of reconstruction states for offline replay.
    #[arg(long)]
    snapshots: Option<PathBuf>,
    #[cfg(feature = "l2o")]
    /// Select the highest current weighted delay and preference cost among four sets.
    #[arg(long, conflicts_with = "removal_model")]
    removal_cost: bool,
    #[cfg(feature = "l2o")]
    /// Rank four removal sets with the supplied model.
    #[arg(long)]
    removal_model: Option<PathBuf>,
    #[arg(short, long)]
    output: Option<PathBuf>,
    /// Use expanding with 1 or 4 workers. Other forced strategies use 1 worker.
    #[arg(long, value_enum)]
    strategy: Option<Strategy>,
    /// Give expanding a separate LR budget. --seconds then covers insertion and SA.
    #[arg(long, conflicts_with = "steps")]
    plan_seconds: Option<f64>,
    /// Maximum blocks added per expansion (default 20 for --strategy expanding).
    #[arg(long)]
    horizon_size: Option<usize>,
    /// Use 1 or 4 workers. Four workers run a portfolio unless expanding is selected.
    #[arg(long, default_value_t = 1)]
    workers: usize,
    /// 네 worker를 쓸 때 면적 수요에 따른 기본 조합을 대신할 portfolio.
    #[arg(long, value_enum)]
    portfolio: Option<Portfolio>,
    /// Wall-clock search budget after geometry preparation.
    #[arg(long, default_value_t = 60.)]
    seconds: f64,
    /// Replace the wall-clock budget with fixed-width placement/repair attempts.
    #[arg(long, conflicts_with = "seconds")]
    steps: Option<usize>,
    #[arg(long)]
    lr_rounds: Option<usize>,
    #[arg(long, default_value_t = 0)]
    seed: u64,
    #[arg(long, value_enum, default_value = "auto")]
    cpsat: CpSat,
}
fn main() -> Result<()> {
    let a = Args::parse();
    let input = std::fs::read(&a.instance).with_context(|| a.instance.display().to_string())?;
    let instance = serde_json::from_slice(&input)?;
    let options = Options {
        #[cfg(feature = "l2o")]
        removal: if let Some(path) = a.removal_model {
            yard::ranking::Removal::Model(path)
        } else if a.removal_cost {
            yard::ranking::Removal::Cost
        } else {
            yard::ranking::Removal::Original
        },
        #[cfg(feature = "l2o")]
        snapshots: a.snapshots,
        strategy: a.strategy,
        plan_seconds: a.plan_seconds,
        horizon_size: a.horizon_size,
        portfolio: a.portfolio,
        workers: a.workers,
        seed: a.seed,
        seconds: a.seconds,
        steps: a.steps,
        cpsat: a.cpsat,
        lr_rounds: a.lr_rounds,
    };
    let solution = yard::solve(&instance, &options)?;
    if let Some(warning) = &solution.cpsat_warning {
        eprintln!("{warning}");
    }
    let out: Box<dyn Write> = if let Some(path) = a.output {
        anyhow::ensure!(
            path.canonicalize().ok() != a.instance.canonicalize().ok(),
            "input and output must differ"
        );
        Box::new(File::create(path)?)
    } else {
        Box::new(io::stdout().lock())
    };
    let mut writer = BufWriter::new(out);
    serde_json::to_writer(&mut writer, &solution)?;
    writeln!(writer)?;
    writer.flush()?;
    Ok(())
}
