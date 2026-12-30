use crate::render::Markdown;
use crate::style::{colors, dim};
use crossterm::event::{self, Event, KeyCode, KeyModifiers};
use crossterm::terminal;
use engine::pace::Pace;
use std::future::Future;
use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};
use tokio::sync::Notify;

/// Keys come one by one and are not shown. Ends when dropped, also in a panic.
struct Raw;

impl Raw {
    fn start() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        print!("\x1b[?25l");
        Ok(Self)
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        print!("\r\x1b[K\x1b[?25h");
        let _ = io::stdout().flush();
        let _ = terminal::disable_raw_mode();
    }
}

/// Listens for Esc and Ctrl+C on a thread of its own.
///
/// Not crossterm's `EventStream`: when dropped it cuts short the next question
/// for the cursor position, and the prompt then lands on top of the text.
struct Keys {
    stop: Arc<Notify>,
    over: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Keys {
    fn listen() -> Self {
        let (stop, over) = (Arc::new(Notify::new()), Arc::new(AtomicBool::new(false)));
        let (tell, ended) = (stop.clone(), over.clone());
        let thread = std::thread::spawn(move || {
            while !ended.load(Ordering::Relaxed) {
                match event::poll(Duration::from_millis(40)) {
                    Ok(true) => {}
                    Ok(false) => continue,
                    Err(_) => return,
                }
                let Ok(Event::Key(key)) = event::read() else { continue };
                let interrupt = key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL);
                if key.code == KeyCode::Esc || interrupt {
                    tell.notify_one();
                }
            }
        });
        Self { stop, over, thread: Some(thread) }
    }
}

impl Drop for Keys {
    /// Waits for the thread, so that it takes no key meant for the prompt.
    fn drop(&mut self) {
        self.over.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub enum Outcome<T> {
    Done(T),
    /// The user stopped it. Holds what was shown so far.
    Stopped(String),
}

/// Runs `work` with a line that says it is busy, then with the text it sends.
pub async fn watch<T: Send + 'static>(
    doing: &str,
    mut text: UnboundedReceiver<String>,
    work: impl Future<Output = anyhow::Result<T>> + Send + 'static,
) -> anyhow::Result<Outcome<T>> {
    let raw = Raw::start()?;
    let keys = Keys::listen();
    let mut frame = tokio::time::interval(Duration::from_millis(16));
    frame.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut work = tokio::spawn(work);
    let mut result = None;

    let width = terminal::size().map_or(80, |(w, _)| usize::from(w));
    let mut page = Markdown::new(io::stdout(), width.saturating_sub(1), colors());
    let (mut pace, mut shown) = (Pace::default(), String::new());
    let (started, mut last, mut said) = (Instant::now(), Instant::now(), None);

    loop {
        tokio::select! {
            Some(piece) = text.recv() => pace.push(&piece),
            done = &mut work, if result.is_none() => result = Some(done?),
            () = keys.stop.notified() => {
                work.abort();
                page.finish()?;
                drop(keys);
                drop(raw);
                return Ok(Outcome::Stopped(shown));
            }
            _ = frame.tick() => {
                let piece = pace.take(last.elapsed().as_secs_f64());
                last = Instant::now();
                if !piece.is_empty() {
                    if shown.is_empty() {
                        print!("\r\x1b[K");
                    }
                    shown.push_str(&piece);
                    page.push(&piece)?;
                } else if result.is_some() && text.is_empty() {
                    break;
                } else if shown.is_empty() && said != Some(started.elapsed().as_secs()) {
                    let seconds = started.elapsed().as_secs();
                    said = Some(seconds);
                    let line: String = format!("  {doing} {seconds}s, Esc to stop").chars().take(width.saturating_sub(1)).collect();
                    print!("\r\x1b[K{}", dim(&line));
                    io::stdout().flush()?;
                }
            }
        }
    }
    page.finish()?;
    drop(keys);
    drop(raw);
    result.expect("the loop ends with a result").map(Outcome::Done)
}

/// The same for work that sends no text.
pub async fn wait<T: Send + 'static>(
    doing: &str,
    work: impl Future<Output = anyhow::Result<T>> + Send + 'static,
) -> anyhow::Result<Option<T>> {
    let (_, silent) = unbounded_channel();
    Ok(match watch(doing, silent, work).await? {
        Outcome::Done(value) => Some(value),
        Outcome::Stopped(_) => None,
    })
}

/// Like [`wait`], and prints each line from `lines` as it comes, above the
/// busy line. A `Step::Doing` changes what the busy line says.
pub async fn steps<T: Send + 'static>(
    mut doing: String,
    mut lines: UnboundedReceiver<Step>,
    work: impl Future<Output = anyhow::Result<T>> + Send + 'static,
) -> anyhow::Result<Option<T>> {
    let raw = Raw::start()?;
    let keys = Keys::listen();
    let mut tick = tokio::time::interval(Duration::from_millis(250));
    let mut work = tokio::spawn(work);
    let width = terminal::size().map_or(80, |(w, _)| usize::from(w)).saturating_sub(1);
    let started = Instant::now();
    let status = |doing: &str| -> io::Result<()> {
        let line: String = format!("  {doing} {}s, Esc to stop", started.elapsed().as_secs()).chars().take(width).collect();
        print!("\r\x1b[K{}", dim(&line));
        io::stdout().flush()
    };
    let result = loop {
        tokio::select! {
            Some(step) = lines.recv() => match step {
                Step::Doing(now) => {
                    doing = now;
                    status(&doing)?;
                }
                // Raw mode: a new line needs its carriage return.
                Step::Line(line) => {
                    print!("\r\x1b[K{}\r\n", line.replace('\n', "\r\n"));
                    status(&doing)?;
                }
            },
            done = &mut work => break Some(done?),
            () = keys.stop.notified() => {
                work.abort();
                break None;
            }
            _ = tick.tick() => status(&doing)?,
        }
    };
    // Lines sent just before the work ended.
    while let Ok(step) = lines.try_recv() {
        if let Step::Line(line) = step {
            print!("\r\x1b[K{}\r\n", line.replace('\n', "\r\n"));
        }
    }
    drop(keys);
    drop(raw);
    result.transpose()
}

pub enum Step {
    /// What the busy line says from now on.
    Doing(String),
    /// A line to keep on screen.
    Line(String),
}
