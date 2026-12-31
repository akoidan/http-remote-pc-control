mod args;
mod log_queue;
mod logger;
mod server;

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use api::{NativeThread, OsExecuteService};
use clap::Parser;
use mtls::CertService;
use tracing::{error, info};

use crate::args::Args;
use crate::log_queue::LogQueue;

fn main() {
    let args = Args::parse();
    let queue = LogQueue::start(log_queue::print);
    logger::init(args.log_level, queue.clone());
    // before the first message, it turns on the colors
    native::prepare_console();
    // everything happens on this thread, like in Node
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio runtime");
    let result = runtime.block_on(api::with_request_id("init".into(), run(&args)));
    if let Err(e) = &result {
        error!("{e:#}");
        native::wait_for_key();
    }
    queue.flush(Duration::from_secs(1));
    std::process::exit(result.is_err().into());
}

async fn run(args: &Args) -> Result<()> {
    info!("Booting http-remote-pc-control {}", env!("CARGO_PKG_VERSION"));
    native::prepare_process();
    let certs = CertService::new(args.cert_dir()?);
    if args.generate {
        return certs.generate(args.if_missing);
    }
    if let Some(name) = &args.create_client_tls {
        return certs.generate_client(name);
    }
    let tls = certs.server_config()?;
    native::check_permissions()?;
    let router = api::router(NativeThread::start(native::create)?, Arc::new(OsExecuteService), rand::random);
    let listener = server::listen(args.port)?;
    info!("Listening port {}", listener.local_addr()?.port());
    server::serve(listener, tls, router).await
}
