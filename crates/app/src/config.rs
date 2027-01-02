use std::fs;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use api::Switches;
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
    /// Shown in the title of the window, before the ID.
    pub title: String,
    /// TCP for HTTPS and UDP for iroh.
    pub port: u16,
    pub log_level: LogLevel,
    pub iroh: bool,
    pub pairing: bool,
    pub one_time_password: bool,
    pub auto_accept: bool,
    /// What PCs may use.
    pub api: Switches,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: "http-remote".to_owned(),
            port: 5525,
            log_level: LogLevel::Log,
            iroh: true,
            pairing: true,
            one_time_password: false,
            auto_accept: false,
            api: Switches::default(),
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
            let old = read(path)?;
            let mut new = Map::from_iter([("id".to_owned(), config.id.clone().into())]);
            new.extend(old.into_iter().filter(|(name, _)| name != "id"));
            write(path, &new)?;
        }
        config.id = config.id.parse::<Id>().with_context(error)?.to_string();
        Ok(config)
    }

    /// So that people see what they can turn off. Everything else stays as they wrote it.
    pub fn add_switches(&self, path: &Path) -> Result<()> {
        let mut file = read(path)?;
        let all = serde_json::to_value(&self.api)?;
        let missing = |(name, _): (&String, &Value)| file.get("api").is_none_or(|api| api.get(name).is_none());
        if all.as_object().into_iter().flatten().any(missing) {
            file.insert("api".to_owned(), all);
            write(path, &file)?;
        }
        Ok(())
    }

    pub fn id(&self) -> Result<Id> {
        self.id.parse()
    }
}

fn read(path: &Path) -> Result<Map<String, Value>> {
    let text = fs::read_to_string(path)?;
    Ok(serde_json::from_str(text.trim_start_matches('\u{feff}'))?)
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
        assert_eq!((config.port, config.log_level), (5525, LogLevel::Log));
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with(&format!(
            "{{\n  \"id\": \"{}\",\n  \"title\": \"http-remote\",\n  \"port\": 5525,\n  \"logLevel\": \"log\",",
            config.id
        )));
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
    fn missing_switches_are_added_and_turned_on() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("config.json");
        let api = |config: &Config| {
            config.add_switches(&path).unwrap();
            read(&path).unwrap()["api"].clone()
        };
        let all = |files: bool| {
            serde_json::json!({"keyboard": true, "mouse": true, "windows": true, "processes": true, "files": files,
                "clipboard": true, "screenshots": true})
        };
        fs::write(&path, "{\"id\": \"K7QM-2XRD\", \"port\": 6000}").unwrap();
        let config = Config::load_or_create(&path).unwrap();
        assert_eq!((&config.api, api(&config)), (&Switches::default(), all(true)));
        let names: Vec<_> = read(&path).unwrap().keys().cloned().collect();
        assert_eq!(names, ["id", "port", "api"]);

        fs::write(&path, "{\"id\": \"K7QM-2XRD\", \"api\": {\"files\": false}}").unwrap();
        let config = Config::load_or_create(&path).unwrap();
        assert!(!config.api.files && config.api.mouse);
        assert_eq!(api(&config), all(false));

        // nothing to add, so the file isn't touched
        let text = format!("{{\"id\":\"K7QM-2XRD\",   \"api\":{}}}", all(false));
        fs::write(&path, &text).unwrap();
        Config::load_or_create(&path).unwrap().add_switches(&path).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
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
            ("{\"api\": {\"file\": false}}", "unknown field `file`"),
            ("{", "EOF"),
        ] {
            fs::write(&path, text).unwrap();
            let error = format!("{:#}", Config::load_or_create(&path).unwrap_err());
            assert!(error.contains(expected), "{error}");
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
    }
}
