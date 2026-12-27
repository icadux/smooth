//! Where windows are, and putting them back there, with the programs that are not running yet.
use crate::util::{hwnd, monitors, Monitor};
use crate::wins::{self, Lister, Win};
use smooth_core::layouts::{assign, Open, Place};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};
use windows::core::{Interface, HSTRING, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::UI::Shell::{IShellWindows, IWebBrowser2, PathCreateFromUrlW, ShellWindows};
use windows::Win32::UI::WindowsAndMessaging::*;

/// How long a program may take to show its window.
const PATIENCE: Duration = Duration::from_secs(60);
/// Some put themselves elsewhere a moment after they have opened, and some show a picture first.
const SETTLE: Duration = Duration::from_secs(8);

/// Which folder each window of Explorer shows. It may hang, so this is for threads.
fn folders() -> HashMap<isize, String> {
    let mut out: HashMap<isize, String> = HashMap::new();
    let Ok(all) = (unsafe { CoCreateInstance::<_, IShellWindows>(&ShellWindows, None, CLSCTX_ALL) }) else { return out };
    for i in 0..unsafe { all.Count() }.unwrap_or(0) {
        let one = || unsafe {
            let w: IWebBrowser2 = all.Item(&i.into()).ok()?.cast().ok()?;
            let h = w.HWND().ok()?.0;
            let url = HSTRING::from(w.LocationURL().ok()?.to_string());
            let (mut b, mut n) = ([0u16; 1024], 1024);
            PathCreateFromUrlW(&url, PWSTR(b.as_mut_ptr()), &mut n, 0).ok()?;
            Some((h, String::from_utf16_lossy(&b[..n as usize])))
        };
        let Some((h, path)) = one() else { continue };
        // Every tab is in the list; the title is that of the one in front.
        let front = path.rsplit('\\').next().is_some_and(|n| !n.is_empty() && wins::title(h).starts_with(n));
        if front || !out.contains_key(&h) {
            out.insert(h, path);
        }
    }
    out
}
fn is_explorer(w: &Win) -> bool {
    w.exe.to_lowercase().ends_with("\\explorer.exe")
}
fn open(list: &[Win]) -> Vec<Open> {
    let shown = if list.iter().any(is_explorer) { folders() } else { HashMap::new() };
    let one = |w: &Win| Open { id: w.hwnd, aumid: w.aumid.clone(), exe: w.exe.clone(), folder: shown.get(&w.hwnd).cloned().unwrap_or_default(), title: w.title.clone() };
    list.iter().map(one).collect()
}

fn size(m: &Monitor) -> [i32; 4] {
    [m.x, m.y, m.w, m.h]
}
/// Its place, and whether it fills the screen.
fn placed(h: isize) -> Option<([i32; 4], bool)> {
    unsafe {
        let mut r = RECT::default();
        let zoomed = IsZoomed(hwnd(h)).as_bool();
        if zoomed {
            let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            GetWindowPlacement(hwnd(h), &mut p).ok()?;
            r = p.rcNormalPosition;
        } else {
            GetWindowRect(hwnd(h), &mut r).ok()?;
        }
        Some(([r.left, r.top, r.right - r.left, r.bottom - r.top], zoomed))
    }
}
fn screen_of(h: isize, all: &[Monitor]) -> Option<&Monitor> {
    let id = unsafe { MonitorFromWindow(hwnd(h), MONITOR_DEFAULTTONEAREST).0 as isize };
    all.iter().find(|m| m.id == id)
}

/// The windows that can be seen, each with what starts it and what that is called.
pub fn capture(list: Vec<(Win, String, String)>) -> Vec<Place> {
    let all = monitors();
    let wins: Vec<Win> = list.iter().map(|x| x.0.clone()).collect();
    let open = open(&wins);
    let one = |((w, app, name), o): (&(Win, String, String), &Open)| {
        let m = screen_of(w.hwnd, &all)?;
        let (r, maximized) = placed(w.hwnd)?;
        Some(Place {
            app: app.clone(),
            name: name.clone(),
            aumid: w.aumid.clone(),
            exe: w.exe.clone(),
            folder: o.folder.clone(),
            title: w.title.clone(),
            screen: m.name.clone(),
            at: Place::share(r, size(m)),
            maximized,
        })
    };
    list.iter().zip(&open).filter(|(x, _)| !x.0.minimized).filter_map(one).collect()
}

fn start(p: &Place) {
    if p.folder.is_empty() {
        crate::apps::launch(&p.app, false);
    } else {
        crate::util::open(&p.folder);
    }
}
/// Its place on a screen that is there now.
fn target(p: &Place, all: &[Monitor]) -> Option<([i32; 4], isize)> {
    let m = all.iter().find(|m| m.name == p.screen).or(all.first())?;
    Some((p.on(size(m)), m.id))
}
fn is_there(h: isize, p: &Place, all: &[Monitor]) -> bool {
    let Some((to, screen)) = target(p, all) else { return true };
    let Some((r, zoomed)) = placed(h) else { return false };
    let near = r.iter().zip(to).all(|(a, b)| (a - b).abs() <= 2);
    !wins::minimized(h) && zoomed == p.maximized && if zoomed { screen_of(h, all).is_some_and(|m| m.id == screen) } else { near }
}
fn put(h: isize, p: &Place, all: &[Monitor]) {
    if let Some((to, _)) = target(p, all) {
        wins::put(h, to, p.maximized);
    }
}

/// A window on its way to its place.
struct Going {
    id: isize,
    since: Instant,
    tries: u8,
    /// It was started for this, so it may still move by itself.
    new: bool,
    done: bool,
}

/// Puts everything in its place; what is missing is started. Says what did not come. `over` stops it.
pub fn apply(places: &[Place], alone: bool, over: &AtomicBool) -> Vec<String> {
    let lister = Lister::default();
    let own = std::process::id();
    let look = || lister.list().into_iter().filter(|w| w.pid != own).collect::<Vec<_>>();
    let all = monitors();
    let first = look();
    let there = assign(places, &open(&first));
    let mut going: Vec<Option<Going>> = there.iter().map(|w| w.map(|id| Going { id, since: Instant::now(), tries: 0, new: false, done: false })).collect();
    if alone {
        for w in first.iter().filter(|w| !w.minimized && !there.contains(&Some(w.hwnd))) {
            wins::minimize(w.hwnd);
        }
    }
    // The first of the list ends up in front.
    for (g, p) in going.iter().zip(places).rev().filter_map(|(g, p)| Some((g.as_ref()?, p))) {
        if !is_there(g.id, p, &all) {
            put(g.id, p, &all);
        }
        wins::front(g.id);
    }
    let mut started = HashSet::new();
    for (p, _) in places.iter().zip(&going).filter(|(_, g)| g.is_none()) {
        // A second window of a program that is not running yet is its own business.
        if started.insert(if p.folder.is_empty() { &p.app } else { &p.folder }) {
            start(p);
        }
    }
    let end = Instant::now() + PATIENCE;
    while Instant::now() < end && !over.load(SeqCst) && !going.iter().all(|g| g.as_ref().is_some_and(|g| g.done)) {
        std::thread::sleep(Duration::from_millis(300));
        let known: HashSet<isize> = going.iter().flatten().map(|g| g.id).collect();
        for g in &mut going {
            if g.as_ref().is_some_and(|g| !wins::exists(g.id)) {
                *g = None;
            }
        }
        if going.iter().any(Option::is_none) {
            let rest: Vec<Win> = look().into_iter().filter(|w| !known.contains(&w.hwnd)).collect();
            let (at, waiting): (Vec<usize>, Vec<Place>) = places.iter().cloned().enumerate().filter(|(i, _)| going[*i].is_none()).unzip();
            for (i, w) in at.into_iter().zip(assign(&waiting, &open(&rest))) {
                going[i] = w.map(|id| Going { id, since: Instant::now(), tries: 0, new: !first.iter().any(|f| f.hwnd == id), done: false });
            }
        }
        for (g, p) in going.iter_mut().zip(places).filter_map(|(g, p)| Some((g.as_mut()?, p))) {
            if g.done {
                continue;
            }
            let right = is_there(g.id, p, &all);
            // A program that will not have it is left alone.
            if !right && g.tries < 5 {
                g.tries += 1;
                put(g.id, p, &all);
            }
            g.done = if g.new { g.since.elapsed() > SETTLE } else { right || g.tries >= 5 };
        }
    }
    let mut missing: Vec<String> = places.iter().zip(&going).filter(|(_, g)| g.is_none()).map(|(p, _)| p.name.clone()).collect();
    missing.dedup();
    if over.load(SeqCst) {
        missing.clear();
    }
    missing
}

#[cfg(test)]
mod tests {
    use super::*;
    /// What would be remembered of this desktop. Moves nothing.
    #[test]
    #[ignore]
    fn print_places() {
        crate::util::thread("test", || {
            let list = Lister::default().list().into_iter().map(|w| (w.clone(), w.exe.clone(), w.title.clone())).collect();
            for p in capture(list) {
                println!("{} [{}] {:?} max {} on {}", p.exe.rsplit('\\').next().unwrap_or(""), p.folder, p.at, p.maximized, p.screen);
            }
        });
        std::thread::sleep(Duration::from_secs(2));
    }
}
