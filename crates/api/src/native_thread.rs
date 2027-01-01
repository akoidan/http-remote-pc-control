use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc;

use anyhow::{Context, Result, anyhow};
use native::NativeModule;
use tokio::sync::oneshot;

use crate::request::{REQUEST_ID, request_id};

type Job = Box<dyn FnOnce(&dyn NativeModule) + Send>;

/// Runs calls to the operating system on one thread, one after another. Windows ties hotkeys, shared input and the
/// keyboard layout to a thread. And if a window hangs while it gets focused, other requests still get answers.
#[derive(Clone)]
pub struct NativeThread(mpsc::Sender<Job>);

impl NativeThread {
    /// `create` runs on the new thread.
    pub fn start(create: impl FnOnce() -> Result<Box<dyn NativeModule>> + Send + 'static) -> Result<Self> {
        let (jobs, received) = mpsc::channel::<Job>();
        let (created, result) = mpsc::channel();
        std::thread::Builder::new().name("native".to_owned()).spawn(move || {
            let native = match create() {
                Ok(native) => native,
                Err(e) => return drop(created.send(Err(e))),
            };
            let _ = created.send(Ok(()));
            for job in received {
                job(&*native);
            }
        })?;
        result.recv().context("Native thread crashed")??;
        Ok(Self(jobs))
    }

    /// Every call fails.
    #[cfg(test)]
    pub(crate) fn stopped() -> Self {
        Self(mpsc::channel().0)
    }

    pub async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn NativeModule) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let (answer, result) = oneshot::channel();
        let id = request_id().unwrap_or_else(|| "native".into());
        let job = move |native: &dyn NativeModule| {
            let work = || REQUEST_ID.sync_scope(id, || work(native));
            let result = catch_unwind(AssertUnwindSafe(work));
            let _ = answer.send(result.unwrap_or_else(|_| Err(anyhow!("Native call crashed"))));
        };
        self.0.send(Box::new(job)).ok().context("Native thread is stopped")?;
        result.await.context("Native thread is stopped")?
    }
}
