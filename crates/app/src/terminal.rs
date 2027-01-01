use std::io::{self, IsTerminal, Write};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use api::{Decision, PairingUi, Question};
use requestty::prompt::backend::get_backend;
use requestty::prompt::events::{CrosstermEvents, EventIterator, KeyEvent};
use tracing::{info, warn};

pub fn is_terminal() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}

pub fn set_title(title: &str) {
    if is_terminal() {
        let _ = crossterm::execute!(io::stdout(), crossterm::terminal::SetTitle(title));
    }
}

/// Asks in the window of this app. Never takes the focus: that would take it from a game, and key presses from paired
/// PCs would answer the question.
#[derive(Default)]
pub struct Terminal(Arc<Mutex<()>>);

impl PairingUi for Terminal {
    fn show_password(&self, who: &str, password: &str) {
        info!("One-time password for {who}: \x1b[1;32m{} {}\x1b[22;39m", &password[..3], &password[3..]);
    }

    fn ask(&self, question: Question) -> Pin<Box<dyn Future<Output = Decision> + Send>> {
        if !is_terminal() {
            warn!("There is no terminal to ask the user. Turn on oneTimePassword and autoAccept in config.json");
            return Box::pin(async { Decision::Decline });
        }
        let stop = Stop(Arc::default());
        let (stopped, terminal) = (stop.0.clone(), self.0.clone());
        // Its own thread: reading the keyboard blocks, and a paused console as well
        let answer = tokio::task::spawn_blocking(move || {
            let _terminal = terminal.lock();
            ask(&question, &stopped).unwrap_or(Decision::Decline)
        });
        Box::pin(async move {
            let _stop = stop;
            answer.await.unwrap_or(Decision::Decline)
        })
    }
}

/// Closes the question when nobody waits for it anymore.
struct Stop(Arc<AtomicBool>);

impl Drop for Stop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

fn ask(question: &Question, stop: &AtomicBool) -> anyhow::Result<Decision> {
    // typed before the question was visible, "Up, Enter" would accept it
    while crossterm::event::poll(Duration::ZERO)? {
        crossterm::event::read()?;
    }
    let replaces = if question.replaces { " It replaces the PC that had this name before." } else { "" };
    let message = format!("{} wants to control this PC [{}].{replaces}", question.who, question.own_fingerprint);
    let choices = ["Accept", "Decline", "Decline and turn pairing off"];
    let select = requestty::Question::select("answer")
        .message(message)
        .choices(choices)
        .default(1)
        .on_esc(requestty::OnEsc::Terminate)
        .build();
    let mut keyboard = Keyboard { stop, events: CrosstermEvents::new() };
    let mut out = io::stdout().lock();
    // the terminal flashes or beeps
    out.write_all(b"\x07")?;
    let answer = requestty::prompt_one_with(select, &mut get_backend(out), &mut keyboard)?;
    Ok(match answer.as_list_item().map(|item| item.index) {
        Some(0) => Decision::Accept,
        Some(2) => Decision::DeclineAndTurnOff,
        _ => Decision::Decline,
    })
}

struct Keyboard<'a> {
    stop: &'a AtomicBool,
    events: CrosstermEvents,
}

impl EventIterator for Keyboard<'_> {
    fn next_event(&mut self) -> io::Result<KeyEvent> {
        while !self.stop.load(Ordering::Relaxed) {
            if crossterm::event::poll(Duration::from_millis(50))? {
                return self.events.next_event();
            }
        }
        Err(io::Error::other("nobody waits for the answer"))
    }
}
