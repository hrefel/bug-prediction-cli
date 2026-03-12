mod cli;
mod core;
mod dataset;
mod ml;

use cli::Cli;

fn main() {
    Cli::run();
}
