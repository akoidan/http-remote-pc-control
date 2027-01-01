use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Parser;

use crate::config::LogLevel;

/// Allow to controll current PC via https. Keyboard/mouse/window events or launch applications
#[derive(Debug, Parser)]
#[command(
    name = "http-remote-pc-control",
    version,
    after_help = "Refer to https://github.com/akoidan/http-remote-pc-control for more documentation"
)]
pub struct Args {
    /// Overrides logLevel of config.json. Set to debug to print more info
    #[arg(long, value_enum)]
    pub log_level: Option<LogLevel>,
    /// Folder with config.json, private.key and the public keys of PCs that may control this one (allowed)
    /// [default: http-remote-pc-control in %APPDATA% or ~/.config]
    #[arg(long)]
    pub config_dir: Option<PathBuf>,
}

impl Args {
    pub fn config_dir(&self) -> Result<PathBuf> {
        if let Some(dir) = &self.config_dir {
            return std::path::absolute(dir).with_context(|| format!("Wrong path {}", dir.display()));
        }
        let (variable, folder) =
            if cfg!(windows) { ("APPDATA", "AppData/Roaming") } else { ("XDG_CONFIG_HOME", ".config") };
        let config = match std::env::var_os(variable).filter(|v| !v.is_empty()) {
            Some(dir) => PathBuf::from(dir),
            None => std::env::home_dir().context("There is no home directory")?.join(folder),
        };
        Ok(config.join("http-remote-pc-control"))
    }
}
