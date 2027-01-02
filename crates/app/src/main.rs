mod args;
mod config;
mod iroh_server;
mod log_queue;
mod logger;
mod server;
mod terminal;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use api::{ConnectService, NativeThread, OsExecuteService, PairingSettings};
use clap::Parser;
use identity::{KeyFolder, PrivateKey};
use tracing::{error, info, warn};

use crate::args::Args;
use crate::config::Config;
use crate::log_queue::LogQueue;
use crate::terminal::Terminal;

fn main() {
    native::run_app(start);
}

/// Ends the process.
fn start() {
    let args = Args::try_parse().unwrap_or_else(|e| {
        // also --help and --version
        let _ = e.print();
        native::wait_for_key();
        std::process::exit(e.exit_code());
    });
    let queue = LogQueue::start(log_queue::print);
    let config = args.config_dir().and_then(|dir| Ok((Config::load_or_create(&dir.join("config.json"))?, dir)));
    // the argument wins, and a broken config can't say what it wants
    let level = args.log_level.or(config.as_ref().ok().map(|(config, _)| config.log_level));
    logger::init(level.unwrap_or_default(), queue.clone());
    // before the first message, it turns on the colors
    native::prepare_console();
    // everything happens on this thread, like in Node
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio runtime");
    if args.restarted {
        tracing::debug!("Started again to get more rights");
    }
    let result = runtime.block_on(api::with_request_id("init".into(), async {
        let (config, dir) = config?;
        if let Some(name) = &args.create_client {
            return create_client(name, &config, &dir);
        }
        // without a terminal nobody would expect the question
        if !args.restarted && terminal::is_terminal() && native::restart_with_rights(&args.for_restart(&dir))? {
            return Ok(());
        }
        run(&config, &dir).await
    }));
    if let Err(e) = &result {
        error!("{e:#}");
    }
    queue.flush(Duration::from_secs(1));
    if result.is_err() || args.create_client.is_some() {
        native::wait_for_key();
    }
    std::process::exit(result.is_err().into());
}

fn create_client(name: &str, config: &Config, dir: &Path) -> Result<()> {
    let allowed = KeyFolder::new(dir.join("allowed"));
    let files = identity::create_client(name, &std::env::current_dir()?, &allowed)?;
    info!("Certificate: {}", files.certificate.display());
    info!("Secret key: {}", files.key.display());
    info!(
        "{name} can control this PC now, on port {}. To stop that delete {name}.pub in {}",
        config.port,
        allowed.dir().display()
    );
    Ok(())
}

fn log_switches(config: &Config, dir: &Path) -> Result<()> {
    if let Err(e) = config.add_switches(&dir.join("config.json")) {
        warn!("Unable to add the missing settings to config.json: {e:#}");
    }
    let switches = serde_json::to_value(&config.api)?;
    let off = switches.as_object().into_iter().flatten().filter(|(_, on)| **on == false);
    let off: Vec<_> = off.map(|(name, _)| name.as_str()).collect();
    if !off.is_empty() {
        info!("Turned off in config.json: {}", off.join(", "));
    }
    Ok(())
}

async fn run(config: &Config, dir: &Path) -> Result<()> {
    info!("Booting http-remote-pc-control {}", env!("CARGO_PKG_VERSION"));
    native::prepare_process();
    let id = config.id()?;
    terminal::set_title(&format!("{} {id}", config.title));
    let private_key = PrivateKey::load_or_create(&dir.join("private.key"))?;
    let key = private_key.public_key()?;
    // for people who don't pair, they copy it to the other PC
    if let Err(e) = KeyFolder::new(dir.to_owned()).update(&id.to_string(), &key) {
        warn!("Unable to save the public key of this PC: {e:#}");
    }
    let tls = identity::server_config(&private_key, dir)?;
    native::check_permissions()?;

    let allowed = Arc::new(KeyFolder::new(dir.join("allowed")));
    let settings = PairingSettings {
        enabled: config.pairing,
        one_time_password: config.one_time_password,
        auto_accept: config.auto_accept,
    };
    let connect =
        ConnectService::new(settings, id.clone(), key.clone(), allowed.clone(), Arc::new(Terminal::default()));
    let native = NativeThread::start(native::create)?;
    let router = api::router(native, Arc::new(OsExecuteService), rand::random, connect.clone(), &config.api);
    log_switches(config, dir)?;
    let listener = server::listen(config.port)?;
    info!("Listening port {}", listener.local_addr()?.port());
    if dir.join("certs").exists() && allowed.is_empty()? {
        warn!("Certificates in {} aren't used anymore, PCs have to be paired once", dir.join("certs").display());
    }
    if config.pairing {
        info!(
            "To control this PC run \x1b[1;32mhotkey-hub --pair {id}\x1b[22;39m, its fingerprint is {}",
            key.fingerprint()
        );
        if !terminal::is_terminal() && !config.auto_accept {
            warn!("There is no terminal to accept PCs. To pair turn on oneTimePassword and autoAccept in config.json");
        }
    }
    if config.iroh {
        // its servers can be slow or not available, HTTPS doesn't wait for them
        tokio::spawn(iroh_server::serve(private_key, id, config.port, router.clone(), connect, allowed));
    }
    server::serve(listener, tls, key, router).await
}
