//! Measuring and emptying caches. Only when asked to, and never what is young or in use.
use smooth_core::cleanup::{owner, safe_temp, works, Kind, DAY, KINDS};
use std::fs::{self, DirEntry, Metadata};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use windows::core::PCWSTR;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::UI::Shell::*;

pub type Sizes = [u64; KINDS];

/// Links lead out of the folder, so they are neither followed nor removed.
fn is_link(m: &Metadata) -> bool {
    m.file_attributes() & 0x400 != 0
}
fn old(m: &Metadata, min: u64) -> bool {
    // A copied file keeps the date it had, so the day it came here counts as well.
    let age = |t: std::io::Result<SystemTime>| t.ok().and_then(|t| SystemTime::now().duration_since(t).ok()).map_or(0, |d| d.as_secs());
    min == 0 || age(m.modified()).min(age(m.created())) >= min
}
fn list(dir: &Path) -> Vec<(DirEntry, Metadata)> {
    fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| Some((e.metadata().ok()?, e))).map(|(m, e)| (e, m)).filter(|(_, m)| !is_link(m)).collect()
}

/// The files old enough, with their sizes; removed as well if `clean`. What is in use refuses, and stays.
fn walk(path: &Path, m: &Metadata, min: u64, clean: bool) -> u64 {
    if m.is_dir() {
        let sum = list(path).iter().map(|(e, m)| walk(&e.path(), m, min, clean)).sum();
        // Only an empty one can be removed this way, and one made today may be waited for.
        if clean && old(m, min) {
            let _ = fs::remove_dir(path);
        }
        sum
    } else if old(m, min) && (!clean || fs::remove_file(path).is_ok()) {
        m.len()
    } else {
        0
    }
}
fn inside(dir: &Path, min: u64, clean: bool) -> u64 {
    list(dir).iter().map(|(e, m)| walk(&e.path(), m, min, clean)).sum()
}

fn var(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute())
}
fn temp(kind: Kind, clean: bool) -> u64 {
    let dir = std::env::temp_dir();
    if !safe_temp(&dir.to_string_lossy()) {
        return 0;
    }
    list(&dir).iter().filter(|(e, _)| owner(&e.file_name().to_string_lossy()) == Some(kind)).map(|(e, m)| walk(&e.path(), m, DAY, clean)).sum()
}

const BROWSERS: [(&str, &str); 3] = [(r"Google\Chrome\User Data", "chrome.exe"), (r"Microsoft\Edge\User Data", "msedge.exe"), (r"BraveSoftware\Brave-Browser\User Data", "brave.exe")];

fn one(kind: Kind, clean: bool, running: &[String]) -> u64 {
    let (local, roaming) = (var("LOCALAPPDATA"), var("APPDATA"));
    let below = |base: &Option<PathBuf>, dirs: &[&str], min| base.iter().flat_map(|b| dirs.iter().map(move |d| b.join(d))).map(|d| inside(&d, min, clean)).sum::<u64>();
    match kind {
        Kind::Temp | Kind::Remotion => temp(kind, clean),
        Kind::Adobe => temp(kind, clean) + below(&roaming, &[r"Adobe\Common\Media Cache Files", r"Adobe\Common\Media Cache", r"Adobe\Common\Peak Files"], DAY),
        Kind::Browser => {
            let Some(local) = local else { return 0 };
            let mut sum = 0;
            // Taking files away under a running browser breaks its cache.
            for (data, _) in BROWSERS.iter().filter(|b| !clean || !running.iter().any(|r| r == b.1)) {
                for (profile, m) in list(&local.join(data)) {
                    if m.is_dir() {
                        sum += ["Cache", "Code Cache", "GPUCache"].iter().map(|d| inside(&profile.path().join(d), 0, clean)).sum::<u64>();
                    }
                }
            }
            sum
        }
        Kind::Thumbnails => {
            let Some(dir) = local.map(|l| l.join(r"Microsoft\Windows\Explorer")) else { return 0 };
            list(&dir).iter().filter(|(e, _)| e.file_name().to_string_lossy().starts_with("thumbcache_")).map(|(e, m)| walk(&e.path(), m, 0, clean)).sum()
        }
        Kind::Shaders => below(&local, &["D3DSCache", r"NVIDIA\DXCache", r"NVIDIA\GLCache"], DAY),
        Kind::RecycleBin => bin(clean),
    }
}

fn bin(clean: bool) -> u64 {
    unsafe {
        let mut i = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
        if SHQueryRecycleBinW(PCWSTR::null(), &mut i).is_err() || i.i64NumItems == 0 {
            return 0;
        }
        if clean && SHEmptyRecycleBinW(None, PCWSTR::null(), SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND).is_err() {
            return 0;
        }
        i.i64Size.max(0) as u64
    }
}

/// The names of all running programs, in small letters.
fn running() -> Vec<String> {
    let mut v = vec![];
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(s, &mut e).is_ok();
        while more {
            v.push(crate::util::text(&e.szExeFile).to_lowercase());
            more = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    v
}
/// The program that needs its temporary files right now, if there is one.
pub fn busy() -> Option<&'static str> {
    running().iter().find_map(|r| works(r))
}

/// How much each kind would give back.
pub fn measure() -> Sizes {
    Kind::ALL.map(|k| one(k, false, &[]))
}
/// Empty what was chosen. Returns how much is gone.
pub fn clean(chosen: [bool; KINDS]) -> u64 {
    let running = running();
    let quiet = !running.iter().any(|r| works(r).is_some());
    Kind::ALL.iter().zip(chosen).filter(|(k, on)| *on && (quiet || !k.needs_quiet())).map(|(k, _)| one(*k, true, &running)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn young_files_and_busy_files_stay() {
        let dir = std::env::temp_dir().join(format!("smooth-cache-{}", std::process::id()));
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("sub").join("new.bin"), [0; 10]).unwrap();
        fs::write(dir.join("held.bin"), [0; 20]).unwrap();
        assert_eq!((inside(&dir, DAY, true), inside(&dir, 0, false)), (0, 30));
        // Open without sharing, as programs do with what they work on.
        use std::os::windows::fs::OpenOptionsExt;
        let held = fs::OpenOptions::new().read(true).share_mode(0).open(dir.join("held.bin")).unwrap();
        assert_eq!(inside(&dir, 0, true), 10);
        assert!(!dir.join("sub").exists() && dir.join("held.bin").exists());
        drop(held);
        fs::remove_dir_all(&dir).unwrap();
    }
}
