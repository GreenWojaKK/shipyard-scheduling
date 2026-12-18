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
#[command(version, about = "Schedule blocks in assembly bays")]
struct Args {
    instance: PathBuf,
    #[arg(short, long)]
    output: Option<PathBuf>,
    /// Omit to select a strategy from the instance and initial placement.
    #[arg(long, value_enum)]
    strategy: Option<Strategy>,
    /// Four workers run a portfolio. One worker runs a single strategy.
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
        strategy: a.strategy,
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
