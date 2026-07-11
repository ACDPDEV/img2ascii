use std::process;

use clap::Parser;
use img2ascii::{Cli, Commands};

#[tokio::main]
async fn main() {
    let cli = Cli::parse();

    match cli.command {
        Some(Commands::Gif { input, frames, output_dir }) => {
            if let Err(e) = img2ascii::run_gif(input, frames, output_dir) {
                eprintln!("error: {e}");
                process::exit(1);
            }
        }
        Some(Commands::Barrel { name, sprites }) => {
            if let Err(e) = img2ascii::run_barrel(name, sprites) {
                eprintln!("error: {e}");
                process::exit(1);
            }
        }
        Some(Commands::Gif2Headers { input, frames, name, width, height, bg, single_file }) => {
            if let Err(e) = img2ascii::run_gif2headers(input, frames, name, width, height, bg, single_file) {
                eprintln!("error: {e}");
                process::exit(1);
            }
        }
        Some(Commands::Run { input, name, width, height, target_os, tui, bg }) => {
            if tui || input.is_none() {
                if let Err(e) = img2ascii::tui::run_tui().await {
                    eprintln!("error: {e}");
                    process::exit(1);
                }
            } else {
                if let Err(e) = img2ascii::run(input.unwrap(), name, width, height, target_os.into(), bg).await {
                    eprintln!("error: {e}");
                    process::exit(1);
                }
            }
        }
        None => {
            // No subcommand — use legacy flat args
            if cli.tui || cli.input.is_none() {
                if let Err(e) = img2ascii::tui::run_tui().await {
                    eprintln!("error: {e}");
                    process::exit(1);
                }
            } else {
                if let Err(e) = img2ascii::run(cli.input.unwrap(), cli.name, cli.width, cli.height, cli.target_os.into(), cli.bg).await {
                    eprintln!("error: {e}");
                    process::exit(1);
                }
            }
        }
    }
}
