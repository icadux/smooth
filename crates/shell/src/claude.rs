//! Claude Code as a helper: the plan's limits, and the chat. It signs in by itself; Smooth never sees a key.
use smooth_core::chat::{self, Chat, Event};
use smooth_core::usage::{self, Plan};
use smooth_platform::util;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

const NO_WINDOW: u32 = 0x0800_0000;

/// Where it is installed.
pub fn exe() -> Option<PathBuf> {
    let own = std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(r".local\bin\claude.exe"));
    let path = std::env::var_os("PATH").unwrap_or_default();
    own.into_iter().chain(std::env::split_paths(&path).filter(|p| p.is_absolute()).map(|p| p.join("claude.exe"))).find(|p| p.is_file())
}
/// It works in an empty folder of its own and knows nothing of the projects on this PC. A key for the paid API is kept from it,
/// so that nothing is ever billed beside the plan.
pub fn command(exe: &Path) -> std::io::Result<Command> {
    let room = util::data_dir().join("claude");
    std::fs::create_dir_all(&room)?;
    let mut c = Command::new(exe);
    c.current_dir(room).creation_flags(NO_WINDOW).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    for k in ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_USE_BEDROCK", "CLAUDE_CODE_USE_VERTEX", "CLAUDE_CODE_USE_FOUNDRY", "CLAUDECODE"] {
        c.env_remove(k);
    }
    Ok(c)
}
/// Its own window, where the user signs in.
pub fn sign_in() -> bool {
    exe().is_some_and(|e| util::run(&e.to_string_lossy(), "auth login", false))
}

/// What Claude Code said about the limits last.
fn file() -> PathBuf {
    util::data_dir().join("claude-usage.jsonl")
}
fn stamp(p: &Path) -> Option<i64> {
    Some(p.metadata().ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64)
}
/// Where Claude Code keeps its conversations.
fn projects() -> Option<PathBuf> {
    let home = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(".claude")))?;
    Some(home.join("projects"))
}
/// When something was last written in one of them, in a terminal or in the app. Only the dates are looked at.
fn last_used() -> i64 {
    let list = |p: PathBuf| std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path());
    let files = projects().into_iter().flat_map(list).flat_map(list).filter(|f| f.extension().is_some_and(|e| e == "jsonl"));
    files.filter_map(|f| stamp(&f)).max().unwrap_or(0)
}

/// Whether it could be asked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ready {
    #[default]
    Unknown,
    Missing,
    SignedOut,
    Yes,
}

/// The answer may be asked for at most every two minutes, and only if Claude was used since.
const PAUSE: Duration = Duration::from_secs(120);
/// After a no there is no hurry.
const LATER: Duration = Duration::from_secs(600);

/// The limits as Claude Code reports them. May take a few seconds, so call it from a thread.
pub fn limits() -> (Option<Plan>, Ready) {
    static LAST: Mutex<Option<(Instant, Ready)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let kept = |ready| (std::fs::read_to_string(file()).ok().and_then(|t| usage::report(&t, stamp(&file())?)), ready);
    let ready = last.map_or(Ready::Unknown, |l| l.1);
    let wait = if ready == Ready::Yes { PAUSE } else { LATER };
    // Something was said a moment ago, but its end may not be counted yet.
    let news = ready != Ready::Yes || last_used() > stamp(&file()).unwrap_or(0);
    if last.is_some_and(|l| l.0.elapsed() < wait) || !news {
        return kept(ready);
    }
    let Some(exe) = exe() else {
        *last = Some((Instant::now(), Ready::Missing));
        return kept(Ready::Missing);
    };
    let text = command(&exe)
        .and_then(|mut c| c.args(["-p", "/usage", "--output-format", "stream-json", "--verbose", "--no-session-persistence", "--safe-mode"]).output())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let ready = if usage::report(&text, 1).is_some() {
        let _ = smooth_core::store::write_atomic(&file(), text.as_bytes());
        Ready::Yes
    } else if usage::signed_out(&text) {
        Ready::SignedOut
    } else {
        Ready::Unknown
    };
    *last = Some((Instant::now(), ready));
    kept(ready)
}

// The chat.

/// What the panel hears of an answer.
#[derive(Clone, Debug)]
pub enum Said {
    Session(String),
    /// All of the answer so far.
    Text(String),
    Done,
    SignedOut,
    Missing,
    Failed(String),
}
/// An answer on its way; it can be stopped.
#[derive(Clone, Default)]
pub struct Answer {
    child: Arc<Mutex<Option<Child>>>,
    stopped: Arc<AtomicBool>,
}
impl Answer {
    pub fn stop(&self) {
        self.stopped.store(true, Relaxed);
        if let Some(c) = self.child.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let _ = c.kill();
        }
    }
    fn is_stopped(&self) -> bool {
        self.stopped.load(Relaxed)
    }
}

const MANNERS: &str = "You are Claude, talking with somebody in a small panel on their Windows taskbar. Answer in the language they write in, briefly and to the point. Write plain text: short paragraphs, simple lists with dashes, no tables and no headings. You have no tools here: you cannot see or change files, open programs or look things up on the web. Say so when it matters. Text between <earlier> tags is what was said before in this conversation.";

/// Ask, and hear the answer as it is written. `tell` is called on another thread.
pub fn ask(c: &Chat, tell: impl Fn(Said) + Send + 'static) -> Answer {
    let (answer, c) = (Answer::default(), c.clone());
    let a = answer.clone();
    util::thread("chat", move || {
        let Some(exe) = exe() else { return tell(Said::Missing) };
        let mut end = turn(&exe, &c, !c.session.is_empty(), &a, &tell);
        if matches!(end, Ok(Event::Forgotten)) && !a.is_stopped() {
            end = turn(&exe, &c, false, &a, &tell);
        }
        tell(match end {
            _ if a.is_stopped() => Said::Done,
            Ok(Event::Done) => Said::Done,
            Ok(Event::SignedOut) => Said::SignedOut,
            Ok(Event::Failed(e)) => Said::Failed(e),
            Ok(_) => Said::Failed(String::new()),
            Err(e) => Said::Failed(e.to_string()),
        });
    });
    answer
}
fn turn(exe: &Path, c: &Chat, resume: bool, a: &Answer, tell: &impl Fn(Said)) -> std::io::Result<Event> {
    let mut cmd = command(exe)?;
    cmd.args(["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--safe-mode", "--strict-mcp-config", "--tools", "", "--system-prompt", MANNERS]);
    if resume {
        cmd.args(["--resume", &c.session]);
    }
    let mut child = cmd.stdin(Stdio::piped()).spawn()?;
    let (stdin, stdout) = (child.stdin.take(), child.stdout.take());
    *a.child.lock().unwrap_or_else(|e| e.into_inner()) = Some(child);
    if a.is_stopped() {
        a.stop();
    }
    // What was typed goes in this way, so that nothing in it can be taken for an option. The end of it starts the work.
    if let Some(mut i) = stdin {
        let _ = i.write_all(chat::prompt(c, resume).as_bytes());
    }
    let (mut text, mut end) = (String::new(), Event::Failed(String::new()));
    let mut told = Instant::now();
    for line in BufReader::new(stdout.ok_or(std::io::ErrorKind::BrokenPipe)?).lines().map_while(Result::ok) {
        match chat::event(&line) {
            Some(Event::Session(s)) => tell(Said::Session(s)),
            Some(Event::More(t)) => {
                text += &t;
                // The words come faster than anyone reads.
                if told.elapsed() > Duration::from_millis(70) {
                    told = Instant::now();
                    tell(Said::Text(text.clone()));
                }
            }
            Some(Event::Whole(t)) if t.len() >= text.len() => text = t,
            Some(Event::Whole(_)) | None => {}
            Some(e) => end = e,
        }
    }
    if !text.is_empty() {
        tell(Said::Text(text));
    }
    if let Some(mut c) = a.child.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = c.wait();
    }
    Ok(end)
}
/// A conversation is deleted here, so what Claude Code kept of it goes too.
pub fn forget(session: &str) {
    if session.len() < 16 || !session.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return;
    }
    let Some(dir) = projects() else { return };
    for d in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let _ = std::fs::remove_file(d.path().join(format!("{session}.jsonl")));
    }
}
