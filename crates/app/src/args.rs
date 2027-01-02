use std::ffi::OsString;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::builder::{OsStr, Resettable};
use clap::{Parser, ValueEnum};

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
    #[arg(long, default_value = Resettable::from(default_config_dir()))]
    pub config_dir: Option<PathBuf>,
    /// Lets another program control this PC, like Postman or your script: creates <NAME>.crt and <NAME>.key for it in the
    /// current folder, allows its key and exits. No restart needed
    #[arg(long, value_name = "NAME")]
    pub create_client: Option<String>,
    /// Set by the app itself when it starts again to get more rights, so that it does it only once
    #[arg(long, hide = true)]
    pub restarted: bool,
}

impl Args {
    /// The folder is always passed, because on Windows the administrator can be another user with another %APPDATA%.
    pub fn for_restart(&self, config_dir: &Path) -> Vec<OsString> {
        let mut arguments = vec!["--restarted".into(), "--config-dir".into(), config_dir.into()];
        if let Some(level) = self.log_level.and_then(|level| level.to_possible_value()) {
            arguments.extend(["--log-level".into(), level.get_name().into()]);
        }
        arguments
    }

    pub fn config_dir(&self) -> Result<PathBuf> {
        let dir = self.config_dir.as_deref().context("There is no home directory, pass --config-dir")?;
        std::path::absolute(dir).with_context(|| format!("Wrong path {}", dir.display()))
    }
}

/// `--help` shows it. `None` without a home directory.
fn default_config_dir() -> Option<OsStr> {
    let (variable, folder) =
        if cfg!(windows) { ("APPDATA", "AppData/Roaming") } else { ("XDG_CONFIG_HOME", ".config") };
    let config = match std::env::var_os(variable).filter(|v| !v.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => std::env::home_dir()?.join(folder),
    };
    Some(config.join("http-remote-pc-control").into_os_string().into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::LogLevel;

    #[test]
    fn the_restarted_app_gets_the_same_settings() {
        let args = Args::parse_from(["app", "--log-level", "debug"]);
        let dir = Path::new("/my folder");
        let restarted = Args::parse_from([OsString::from("app")].into_iter().chain(args.for_restart(dir)));
        assert!(restarted.restarted);
        assert_eq!((restarted.log_level, restarted.config_dir.as_deref()), (Some(LogLevel::Debug), Some(dir)));
    }
}
