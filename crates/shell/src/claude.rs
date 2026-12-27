//! Claude Code as a helper: the plan's limits, and the chat. It signs in by itself; Smooth never sees a key.
use smooth_core::usage::{self, Plan};
use smooth_platform::util;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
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
/// When something was last written in a conversation of Claude Code, in its terminal or in the app. Only the dates are looked at.
fn last_used() -> i64 {
    let home = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(".claude")));
    let Some(dir) = home.map(|h| h.join("projects")) else { return 0 };
    let list = |p: &Path| std::fs::read_dir(p).into_iter().flatten().flatten();
    list(&dir)
        .flat_map(|d| list(&d.path()).collect::<Vec<_>>())
        .filter(|f| f.path().extension().is_some_and(|e| e == "jsonl"))
        .filter_map(|f| f.metadata().ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .max()
        .unwrap_or(0)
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
