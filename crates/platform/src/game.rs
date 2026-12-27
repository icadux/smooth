//! Making room for a game: others get less of the processor, and the moving wallpaper rests. The game is never opened.
use smooth_core::game::may_wait;
use std::collections::HashMap;
use windows::Win32::Foundation::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::*;

struct Process {
    pid: u32,
    parent: u32,
}
fn processes() -> Vec<Process> {
    let mut v = vec![];
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(s, &mut e).is_ok();
        while more {
            v.push(Process { pid: e.th32ProcessID, parent: e.th32ParentProcessID });
            more = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    v
}
pub fn alive(pid: u32) -> bool {
    processes().iter().any(|p| p.pid == pid)
}

/// The game, whoever started it, and whatever it started.
fn family(all: &[Process], game: u32) -> Vec<u32> {
    let parent: HashMap<u32, u32> = all.iter().map(|p| (p.pid, p.parent)).collect();
    let above = |pid: u32| {
        let mut v = vec![pid];
        // Numbers are used again, so there can be a circle.
        while let Some(p) = parent.get(v.last().unwrap_or(&0)).filter(|p| **p != 0 && !v.contains(p)) {
            v.push(*p);
        }
        v
    };
    let mut out = above(game);
    out.extend(all.iter().map(|p| p.pid).filter(|p| above(*p).contains(&game)));
    out
}

/// Works on one process, if it may be changed. Also says when it was started, as its number may be used again.
fn with<T>(pid: u32, f: impl FnOnce(HANDLE, u64) -> T) -> Option<T> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_INFORMATION, false, pid).ok()?;
        let (mut a, mut b, mut k, mut u) = Default::default();
        let known = GetProcessTimes(p, &mut a, &mut b, &mut k, &mut u).is_ok();
        let r = known.then(|| f(p, (a.dwHighDateTime as u64) << 32 | a.dwLowDateTime as u64));
        let _ = CloseHandle(p);
        r
    }
}
/// From one place in the queue to another, if it is still where we think.
fn change(pid: u32, born: Option<u64>, from: PROCESS_CREATION_FLAGS, to: PROCESS_CREATION_FLAGS) -> Option<u64> {
    with(pid, |p, b| unsafe { (born.is_none_or(|x| x == b) && GetPriorityClass(p) == from.0 && SetPriorityClass(p, to).is_ok()).then_some(b) }).flatten()
}

/// Those that were asked to wait.
#[derive(Default)]
pub struct Waiting(Vec<(u32, u64)>);
impl Waiting {
    /// All programs of this user that run at the usual priority go one step below it. They stay open and go on working.
    pub fn start(game: u32, game_exe: &str, keep: &[String]) -> Waiting {
        let all = processes();
        let (us, game_exe) = (std::process::id(), game_exe.to_lowercase());
        let close = family(&all, game);
        let session = |pid| {
            let mut s = 0;
            unsafe { ProcessIdToSessionId(pid, &mut s) }.ok().map(|_| s)
        };
        let ours = session(us);
        let wait = |p: &&Process| {
            p.pid > 4 && p.pid != us && !close.contains(&p.pid) && session(p.pid) == ours && crate::util::process_path(p.pid).is_some_and(|e| may_wait(&e.to_lowercase(), &game_exe, keep))
        };
        Waiting(all.iter().filter(wait).filter_map(|p| Some((p.pid, change(p.pid, None, NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS)?))).collect())
    }
    /// Back to where they were, with what they have started since: it began where they were.
    pub fn end(self) {
        let first = self.0.iter().map(|p| p.1).max().unwrap_or(0);
        let all = processes();
        for (pid, born) in &self.0 {
            let _ = change(*pid, Some(*born), BELOW_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS);
        }
        for p in all.iter().filter(|p| self.0.iter().any(|w| w.0 == p.parent) && !self.0.iter().any(|w| w.0 == p.pid)) {
            if with(p.pid, |_, born| born > first) == Some(true) {
                let _ = change(p.pid, None, BELOW_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS);
            }
        }
    }
}

/// Ask Wallpaper Engine to rest, the way its makers describe. The path of the program, if it runs.
pub fn rest_wallpaper() -> Option<String> {
    let exe = processes().iter().filter_map(|p| crate::util::process_path(p.pid)).find(|p| matches!(p.to_lowercase().rsplit('\\').next(), Some("wallpaper64.exe" | "wallpaper32.exe")))?;
    crate::util::run(&exe, "-control pause", false).then_some(exe)
}
pub fn wake_wallpaper(exe: &str) {
    crate::util::run(exe, "-control play", false);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_family_of_a_game() {
        let all: Vec<Process> = [(10, 1), (20, 10), (30, 20), (40, 1), (50, 60), (60, 50)].map(|(pid, parent)| Process { pid, parent }).into();
        let mut f = family(&all, 20);
        f.sort();
        f.dedup();
        assert_eq!(f, [1, 10, 20, 30]);
        assert!(alive(std::process::id()));
    }
    #[test]
    fn a_program_waits_and_comes_back() {
        use std::os::windows::process::CommandExt;
        // Whoever runs the tests may itself be below the usual priority, and a program begins where its parent is.
        let mut p = std::process::Command::new("ping.exe").args(["-n", "20", "127.0.0.1"]).creation_flags(NORMAL_PRIORITY_CLASS.0).stdout(std::process::Stdio::null()).spawn().unwrap();
        let class = |pid| with(pid, |h, _| unsafe { GetPriorityClass(h) }).unwrap();
        let (pid, before) = (p.id(), class(p.id()));
        assert_eq!(before, NORMAL_PRIORITY_CLASS.0);
        let w = Waiting(vec![(pid, change(pid, None, NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS).unwrap())]);
        assert_eq!(class(pid), BELOW_NORMAL_PRIORITY_CLASS.0);
        w.end();
        assert_eq!(class(pid), before);
        p.kill().unwrap();
        p.wait().unwrap();
    }
}
