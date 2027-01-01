use std::fmt::{self, Write};

use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::{FmtContext, FormatEvent, FormatFields};
use tracing_subscriber::registry::LookupSpan;

use crate::config::LogLevel;
use crate::log_queue::LogQueue;

/// `[12:00:01.123] k3fa: text`. The id of the request has the color of the level.
struct Format;

struct Message<'a>(&'a mut String);

impl Visit for Message<'_> {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        if field.name() == "message" {
            let _ = write!(self.0, "{value:?}");
        }
    }
}

impl<S: Subscriber + for<'a> LookupSpan<'a>, N: for<'a> FormatFields<'a> + 'static> FormatEvent<S, N> for Format {
    fn format_event(&self, _: &FmtContext<'_, S, N>, mut out: Writer<'_>, event: &Event<'_>) -> fmt::Result {
        let mut text = String::new();
        event.record(&mut Message(&mut text));
        let (id_style, style, name) = match *event.metadata().level() {
            Level::ERROR => ("1;91", "31", "ERROR"),
            Level::WARN => ("1;33", "33", "WARN"),
            Level::INFO => ("1;34", "36", "INFO"),
            Level::DEBUG => ("38;5;2", "38;5;7", "DEBUG"),
            Level::TRACE => ("1;35", "38;5;7", "VERBOSE"),
        };
        let time = chrono::Local::now().format("%H:%M:%S%.3f");
        let request = api::request_id();
        let id = request.as_deref().unwrap_or(name);
        if out.has_ansi_escapes() {
            let text = with_line_color(&text, style);
            writeln!(out, "\x1b[38;5;100m[{time}]\x1b[0m \x1b[{id_style}m{id}\x1b[0m: \x1b[{style}m{text}\x1b[0m")
        } else {
            writeln!(out, "[{time}] {id}: {}", without_colors(&text))
        }
    }
}

/// A colored part ends with the default color, this goes back to the color of the line.
fn with_line_color(text: &str, style: &str) -> String {
    text.replace("\x1b[39m", &format!("\x1b[{style}m")).replace("\x1b[22;39m", &format!("\x1b[22;{style}m"))
}

fn without_colors(text: &str) -> String {
    let mut parts = text.split('\x1b');
    let mut result = parts.next().unwrap_or_default().to_owned();
    parts.for_each(|p| result.push_str(p.split_once('m').map_or(p, |(_, rest)| rest)));
    result
}

pub fn init(level: LogLevel, queue: LogQueue) {
    let max = match level {
        LogLevel::Fatal | LogLevel::Error => Level::ERROR,
        LogLevel::Warn => Level::WARN,
        LogLevel::Log => Level::INFO,
        LogLevel::Debug => Level::DEBUG,
        LogLevel::Verbose => Level::TRACE,
    };
    // only our own crates, libraries log a lot
    let ours = tracing_subscriber::filter::filter_fn(move |meta| {
        let target = meta.target().split("::").next().unwrap_or_default();
        *meta.level() <= max && ["http_remote_pc_control", "api", "mtls", "native"].contains(&target)
    });
    use tracing_subscriber::prelude::*;
    let ansi = std::io::IsTerminal::is_terminal(&std::io::stdout());
    let layer =
        tracing_subscriber::fmt::layer().with_writer(queue).with_ansi(ansi).event_format(Format).with_filter(ours);
    tracing_subscriber::registry().with(layer).init();
    // panics would print directly, and a paused console blocks that
    std::panic::set_hook(Box::new(|panic| tracing::error!("{panic}")));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colored_parts_return_to_the_color_of_the_line() {
        let text = "POST:204 \x1b[1;32mmsi\x1b[22;39m \x1b[33m/mouse/click\x1b[39m void";
        assert_eq!(with_line_color(text, "36"), "POST:204 \x1b[1;32mmsi\x1b[22;36m \x1b[33m/mouse/click\x1b[36m void");
        assert_eq!(without_colors(text), "POST:204 msi /mouse/click void");
    }
}
