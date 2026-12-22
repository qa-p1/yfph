use clap::Parser;

#[derive(Parser, Debug)]
#[command(
    name = "yfph-engine",
    version = yfph_core::VERSION,
    about = "yfph background engine"
)]
struct Cli {}

fn main() {
    let _cli = Cli::parse();
    log::debug!("yfph-engine protocol {}", yfph_core::PROTOCOL);
}
