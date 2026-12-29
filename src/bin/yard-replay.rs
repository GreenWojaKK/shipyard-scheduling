use anyhow::Result;
use clap::Parser;
use std::{io, path::PathBuf};

#[derive(Parser)]
#[command(about = "Replay sampled reconstructions from stdin and write JSON lines",
          after_long_help = include_str!("../search/annealing/LICENSE"))]
struct Args {
    instance: PathBuf,
    /// Convert pre-move states and unordered sets to the solver's ranker inputs.
    #[arg(long, conflicts_with = "rollout")]
    removal_features: bool,
    #[arg(long, requires = "removal_features")]
    removal_model: Option<PathBuf>,
    #[arg(long, default_value_t = 1)]
    threads: usize,
    /// Number of randomly chosen states for short continuations.
    #[arg(long, default_value_t = 0)]
    rollout: usize,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let instance = serde_json::from_slice(&std::fs::read(args.instance)?)?;
    if args.removal_features {
        return yard::ranking::export(
            &instance,
            io::stdin().lock(),
            io::BufWriter::new(io::stdout().lock()),
            args.removal_model,
        );
    }
    yard::replay::run(
        &instance,
        io::stdin().lock(),
        io::BufWriter::new(io::stdout().lock()),
        args.threads,
        args.rollout,
    )
}
