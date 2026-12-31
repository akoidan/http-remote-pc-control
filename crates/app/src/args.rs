use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::builder::NonEmptyStringValueParser;
use clap::{Parser, ValueEnum};

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum LogLevel {
    Log,
    Error,
    Warn,
    Debug,
    Verbose,
    Fatal,
}

/// Allow to controll current PC via https. Keyboard/mouse/window events or launch applications
#[derive(Debug, Parser)]
#[command(
    name = "http-remote-pc-control",
    version,
    after_help = "Refer to https://github.com/akoidan/http-remote-pc-control for more documentation"
)]
pub struct Args {
    /// HTTPS port that this app will listen for remote control
    #[arg(long, default_value_t = 5000)]
    pub port: u16,
    /// Generates certificates in the directory if they are missing
    #[arg(long, conflicts_with = "create_client_tls")]
    pub generate: bool,
    /// Do not fail on "generate" if certificates exists already. Generate only if they are missing
    #[arg(long, requires = "generate")]
    pub if_missing: bool,
    /// Generates a directory with specified name with client certificates
    #[arg(long, value_name = "NAME", value_parser = NonEmptyStringValueParser::new())]
    pub create_client_tls: Option<String>,
    /// Log level. Set to debug to print more info
    #[arg(long, value_enum, default_value = "log")]
    pub log_level: LogLevel,
    /// Directory that contains key.pem, cert.pem, ca-cert.pem for MTLS [default: certs in the config folder]
    #[arg(long)]
    pub cert_dir: Option<PathBuf>,
}

impl Args {
    /// By default `%APPDATA%/http-remote-pc-control/certs` or `~/.config/http-remote-pc-control/certs`.
    pub fn cert_dir(&self) -> Result<PathBuf> {
        if let Some(dir) = &self.cert_dir {
            return std::path::absolute(dir).with_context(|| format!("Wrong path {}", dir.display()));
        }
        let (variable, folder) =
            if cfg!(windows) { ("APPDATA", "AppData/Roaming") } else { ("XDG_CONFIG_HOME", ".config") };
        let config = match std::env::var_os(variable).filter(|v| !v.is_empty()) {
            Some(dir) => PathBuf::from(dir),
            None => std::env::home_dir().context("There is no home directory")?.join(folder),
        };
        Ok(config.join("http-remote-pc-control").join("certs"))
    }
}
