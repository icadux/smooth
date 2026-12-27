//! Windows and where they belong, to be put back with one click.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layouts {
    /// Everything that is not part of it goes out of the way.
    pub alone: bool,
    pub list: Vec<Layout>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub name: String,
    pub places: Vec<Place>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    /// What starts it, and what it is called.
    pub app: String,
    pub name: String,
    /// How its window is known.
    pub aumid: String,
    pub exe: String,
    /// The folder that a window of Explorer shows.
    pub folder: String,
    pub title: String,
    /// The name of the screen, and the place there: left, top, width, height as shares of it.
    pub screen: String,
    pub at: [f32; 4],
    pub maximized: bool,
}

/// An open window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Open {
    pub id: isize,
    pub aumid: String,
    pub exe: String,
    pub folder: String,
    pub title: String,
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}
/// The name of the program without its folder, which changes with every update of some.
fn file(p: &str) -> &str {
    p.rsplit(['\\', '/']).next().unwrap_or(p)
}
fn path(p: &str) -> &str {
    p.trim_end_matches(['\\', '/'])
}

impl Place {
    /// How well a window fits: 0 not at all.
    pub fn fits(&self, w: &Open) -> u8 {
        if !self.folder.is_empty() {
            return if same(path(&self.folder), path(&w.folder)) { 4 } else { 0 };
        }
        // A folder that is open is not just any window of Explorer.
        let program = if !self.aumid.is_empty() || !w.aumid.is_empty() { same(&self.aumid, &w.aumid) } else { !self.exe.is_empty() && same(file(&self.exe), file(&w.exe)) };
        match program {
            false => 0,
            true if self.title == w.title => 3,
            true => 2,
        }
    }
    /// In pixels of a screen that is there.
    pub fn on(&self, screen: [i32; 4]) -> [i32; 4] {
        let [x, y, w, h] = screen.map(|v| v as f32);
        let a = self.at;
        [(x + a[0] * w).round() as i32, (y + a[1] * h).round() as i32, (a[2] * w).round() as i32, (a[3] * h).round() as i32]
    }
    pub fn share(r: [i32; 4], screen: [i32; 4]) -> [f32; 4] {
        let [x, y, w, h] = screen.map(|v| v as f32);
        [(r[0] as f32 - x) / w.max(1.0), (r[1] as f32 - y) / h.max(1.0), r[2] as f32 / w.max(1.0), r[3] as f32 / h.max(1.0)]
    }
}

/// Which window goes to which place. The best matches choose first, and nobody gets two.
pub fn assign(places: &[Place], open: &[Open]) -> Vec<Option<isize>> {
    let mut out = vec![None; places.len()];
    let mut pairs: Vec<(u8, usize, usize)> = vec![];
    for (i, p) in places.iter().enumerate() {
        pairs.extend(open.iter().enumerate().map(|(k, w)| (p.fits(w), i, k)).filter(|x| x.0 > 0));
    }
    pairs.sort_by_key(|x| std::cmp::Reverse(x.0));
    let mut taken = std::collections::HashSet::new();
    for (_, i, k) in pairs {
        if out[i].is_none() && taken.insert(k) {
            out[i] = Some(open[k].id);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn win(id: isize, exe: &str, title: &str) -> Open {
        Open { id, exe: exe.into(), title: title.into(), ..Default::default() }
    }
    fn place(exe: &str, title: &str) -> Place {
        Place { exe: exe.into(), title: title.into(), ..Default::default() }
    }
    #[test]
    fn windows_of_one_program_are_told_apart_by_their_titles() {
        let open = [win(1, r"C:\a.exe", "One"), win(2, r"C:\a.exe", "Two"), win(3, r"C:\b.exe", "One")];
        assert_eq!(assign(&[place(r"C:\a.exe", "Two"), place(r"C:\a.exe", "Gone")], &open), [Some(2), Some(1)]);
        assert_eq!(assign(&[place(r"C:\b.exe", ""), place(r"C:\b.exe", ""), place(r"C:\c.exe", "")], &open), [Some(3), None, None]);
    }
    #[test]
    fn an_update_that_moves_the_program_changes_nothing() {
        assert_eq!(assign(&[place(r"C:\x\app-1.0\Chat.exe", "")], &[win(7, r"c:\x\app-1.1\chat.exe", "")]), [Some(7)]);
    }
    #[test]
    fn web_apps_are_not_their_browser() {
        let mut mail = win(1, r"C:\browser.exe", "Mail");
        mail.aumid = "Mail".into();
        assert_eq!(assign(&[place(r"C:\browser.exe", "")], &[mail.clone(), win(2, r"C:\browser.exe", "News")]), [Some(2)]);
        assert_eq!(assign(&[Place { aumid: "mail".into(), ..place(r"C:\browser.exe", "") }], &[win(2, r"C:\browser.exe", ""), mail]), [Some(1)]);
    }
    #[test]
    fn folders_go_by_what_they_show() {
        let shows = |id, f: &str| Open { folder: f.into(), ..win(id, "explorer.exe", "") };
        let p = Place { folder: r"D:\Work\".into(), ..place("explorer.exe", "") };
        assert_eq!(assign(std::slice::from_ref(&p), &[shows(1, r"D:\Other"), shows(2, r"d:\work")]), [Some(2)]);
        assert_eq!(assign(&[p], &[shows(1, r"D:\Other")]), [None]);
    }
    #[test]
    fn places_grow_with_the_screen() {
        let p = Place { at: Place::share([1920, 0, 960, 1080], [1920, 0, 1920, 1080]), ..Default::default() };
        assert_eq!(p.at, [0.0, 0.0, 0.5, 1.0]);
        assert_eq!(p.on([0, 0, 2560, 1440]), [0, 0, 1280, 1440]);
    }
}
