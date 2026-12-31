use std::collections::VecDeque;
use std::io::{self, Write};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tracing::{Level, Metadata};
use tracing_subscriber::fmt::MakeWriter;

/// Bounds memory while the console is paused.
const MAX_LINES: usize = 5000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Output {
    Stdout,
    Stderr,
}

#[derive(Default)]
struct State {
    lines: VecDeque<(Output, String)>,
    dropped: usize,
    /// The thread is printing a line at the moment.
    busy: bool,
}

/// Prints from its own thread. A paused console (selected text, Pause key) blocks whoever prints to it, and requests
/// must not wait for that.
#[derive(Clone)]
pub struct LogQueue(Arc<(Mutex<State>, Condvar)>);

impl LogQueue {
    pub fn start(mut print: impl FnMut(Output, &str) + Send + 'static) -> Self {
        let queue = Self(Arc::default());
        let thread = queue.clone();
        std::thread::spawn(move || {
            loop {
                let (output, line, dropped) = thread.take();
                if dropped > 0 {
                    print(output, &format!("Console was paused, skipped log entries: {dropped}\n"));
                }
                print(output, &line);
                thread.lock().busy = false;
                thread.0.1.notify_all();
            }
        });
        queue
    }

    pub fn push(&self, output: Output, line: String) {
        let mut state = self.lock();
        if state.lines.len() >= MAX_LINES {
            state.lines.pop_front();
            state.dropped += 1;
        }
        state.lines.push_back((output, line));
        drop(state);
        self.0.1.notify_all();
    }

    /// Waits until everything is printed, but not forever.
    pub fn flush(&self, timeout: Duration) {
        let waiting = |state: &mut State| state.busy || !state.lines.is_empty();
        let _ = self.0.1.wait_timeout_while(self.lock(), timeout, waiting);
    }

    fn take(&self) -> (Output, String, usize) {
        let mut state = self.lock();
        loop {
            if let Some((output, line)) = state.lines.pop_front() {
                state.busy = true;
                return (output, line, std::mem::take(&mut state.dropped));
            }
            state = self.0.1.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub fn print(output: Output, text: &str) {
    // nobody to tell if it fails
    let _ = match output {
        Output::Stdout => io::stdout().write_all(text.as_bytes()).and_then(|()| io::stdout().flush()),
        Output::Stderr => io::stderr().write_all(text.as_bytes()),
    };
}

/// One log line, `tracing` writes it at once.
pub struct Line<'a>(&'a LogQueue, Output);

impl Write for Line<'_> {
    fn write(&mut self, text: &[u8]) -> io::Result<usize> {
        self.0.push(self.1, String::from_utf8_lossy(text).into_owned());
        Ok(text.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for LogQueue {
    type Writer = Line<'a>;

    fn make_writer(&'a self) -> Line<'a> {
        Line(self, Output::Stdout)
    }

    fn make_writer_for(&'a self, meta: &Metadata<'_>) -> Line<'a> {
        Line(self, if *meta.level() <= Level::WARN { Output::Stderr } else { Output::Stdout })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn a_paused_console_blocks_nobody_and_loses_only_the_oldest_lines() {
        let (resume, paused) = mpsc::channel::<()>();
        let printed = Arc::new(Mutex::new(Vec::new()));
        let result = printed.clone();
        let queue = LogQueue::start(move |_, text| {
            if text == "first" {
                paused.recv().unwrap();
            }
            result.lock().unwrap().push(text.to_owned());
        });
        queue.push(Output::Stdout, "first".to_owned());
        while !queue.lock().busy {
            std::thread::yield_now();
        }
        for i in 0..MAX_LINES + 3 {
            queue.push(Output::Stdout, i.to_string());
        }
        queue.flush(Duration::from_millis(20)); // gives up
        assert!(printed.lock().unwrap().is_empty());
        resume.send(()).unwrap();
        queue.flush(Duration::from_secs(10));
        let printed = printed.lock().unwrap();
        assert_eq!(printed[..3], ["first", "Console was paused, skipped log entries: 3\n", "3"]);
        assert_eq!(printed.len(), MAX_LINES + 2);
    }
}
