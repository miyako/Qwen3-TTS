//! `qwen3-tts` command line interface.
//!
//! The executable is the only inference entry point: the 4D component launches
//! it as a separate process and never links the model runtime into 4D.

mod args;
mod audio;
mod backend;
mod commands;
mod config;
mod error;
mod models;
mod output;
mod registry;
mod worker;

use clap::Parser;

pub const COMPONENT_NAME: &str = "Qwen3-TTS";
pub const PROTOCOL_VERSION: u32 = 1;
/// Single source of the CLI version: the crate version at build time.
pub const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() {
    let exit = match args::Cli::try_parse() {
        Ok(cli) => commands::run(cli),
        Err(error) => {
            use clap::error::ErrorKind;
            match error.kind() {
                ErrorKind::DisplayHelp
                | ErrorKind::DisplayVersion
                | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {
                    print!("{error}");
                    0
                }
                _ => {
                    eprint!("{error}");
                    2
                }
            }
        }
    };
    std::process::exit(exit);
}
