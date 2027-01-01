use std::fs;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use clap::ValueEnum;
use identity::Id;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    #[default]
    Log,
    Error,
    Warn,
    Debug,
    Verbose,
    Fatal,
}

/// `config.json`
#[derive(Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Config {
    /// Used to find this PC. A new one is made if it's missing.
    pub id: String,
    /// Shown in the title of the window, after the ID.
    pub title: String,
    /// TCP for HTTPS and UDP for iroh.
    pub port: u16,
    pub log_level: LogLevel,
    pub iroh: bool,
    pub pairing: bool,
    pub one_time_password: bool,
    pub auto_accept: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: "http-remote-pc-control".to_owned(),
            port: 5000,
            log_level: LogLevel::Log,
            iroh: true,
            pairing: true,
            one_time_password: false,
            auto_accept: false,
        }
    }
}

impl Config {
    pub fn load_or_create(path: &Path) -> Result<Self> {
        let error = || format!("Unable to read {}", path.display());
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let config = Self { id: Id::random().to_string(), ..Self::default() };
                write(path, &config)?;
                return Ok(config);
            }
            Err(e) => return Err(e).with_context(error),
        };
        let mut config: Self = serde_json::from_str(text.trim_start_matches('\u{feff}')).with_context(error)?;
        ensure!(
            config.one_time_password || !config.auto_accept,
            "{}: autoAccept needs oneTimePassword, otherwise everybody who knows the ID could control this PC",
            path.display()
        );
        if config.id.is_empty() {
            config.id = Id::random().to_string();
            // everything else stays as the user wrote it
            let old: Map<String, Value> = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
            let mut new = Map::from_iter([("id".to_owned(), config.id.clone().into())]);
            new.extend(old.into_iter().filter(|(name, _)| name != "id"));
            write(path, &new)?;
        }
        config.id = config.id.parse::<Id>().with_context(error)?.to_string();
        Ok(config)
    }

    pub fn id(&self) -> Result<Id> {
        self.id.parse()
    }
}

/// Never leaves half of a file.
fn write(path: &Path, config: &impl Serialize) -> Result<()> {
    let error = || format!("Unable to write {}", path.display());
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).with_context(error)?;
    }
    let new = path.with_extension("json.new");
    fs::write(&new, serde_json::to_string_pretty(config)? + "\n").with_context(error)?;
    fs::rename(&new, path).with_context(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_file_has_all_settings_and_keeps_its_id() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("new folder/config.json");
        let config = Config::load_or_create(&path).unwrap();
        assert!(config.iroh && config.pairing && !config.one_time_password && !config.auto_accept);
        assert_eq!((config.port, config.log_level), (5000, LogLevel::Log));
        let text = fs::read_to_string(&path).unwrap();
        assert!(
            text.starts_with(&format!(
                "{{\n  \"id\": \"{}\",\n  \"title\": \"http-remote-pc-control\",\n  \"port\": 5000,\n  \"logLevel\": \"log\",",
                config.id
            ))
        );
        assert_eq!(Config::load_or_create(&path).unwrap(), config);
    }

    #[test]
    fn only_a_missing_id_is_added() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("config.json");
        fs::write(&path, "\u{feff}{\"title\": \"Living room\", \"port\": 6000, \"iroh\": false}").unwrap();
        let config = Config::load_or_create(&path).unwrap();
        assert_eq!(
            (config.title.as_str(), config.port, config.iroh, config.pairing),
            ("Living room", 6000, false, true)
        );
        let expected = format!(
            "{{\n  \"id\": \"{}\",\n  \"title\": \"Living room\",\n  \"port\": 6000,\n  \"iroh\": false\n}}\n",
            config.id
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    }

    #[test]
    fn mistakes_are_errors() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("config.json");
        for (text, expected) in [
            ("{\"autoaccept\": true}", "unknown field `autoaccept`"),
            ("{\"autoAccept\": true}", "autoAccept needs oneTimePassword"),
            ("{\"id\": \"nope\"}", "isn't an ID"),
            ("{\"port\": 70000}", "70000"),
            ("{", "EOF"),
        ] {
            fs::write(&path, text).unwrap();
            let error = format!("{:#}", Config::load_or_create(&path).unwrap_err());
            assert!(error.contains(expected), "{error}");
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
    }
}
