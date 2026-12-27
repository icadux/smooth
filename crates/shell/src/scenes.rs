//! Several bars, windows that go to their places, and text from the screen in another language.
use crate::app::App;
use crate::jobs::{Link, Msg};
use crate::state::*;
use crate::views::topic;
use smooth_core::config::Config;
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::layouts::{Layout, Place};
use smooth_core::translate::{self, Answer, By, Translate};
use smooth_platform::{layouts, read, util, web};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Arc;

/// More of them would be a list nobody turns through.
pub const MOST: usize = 8;

/// What becomes of a translation.
pub enum Step {
    /// Something was chosen, and is being read.
    Reading,
    /// What it says.
    Text(String),
    Done(String),
    Failed(String),
    /// The user thought better of it.
    Dropped,
}

impl App {
    /// The fields with names show what is in the settings.
    pub fn name_drafts(&mut self) {
        let c = &self.st.cfg;
        let all: Vec<(Field, String)> = (c.profiles.list.iter().enumerate().map(|(i, p)| (Field::Profile(i as u8), p.name.clone())))
            .chain(c.layouts.list.iter().enumerate().map(|(i, l)| (Field::Layout(i as u8), l.name.clone())))
            .collect();
        for (f, t) in all {
            self.st.drafts.insert(f, TextBox::new(&t));
        }
    }
    /// Change the lists behind these names.
    fn listed(&mut self, f: impl FnOnce(&mut Config)) {
        self.commit_field();
        self.set_field(None);
        self.set(f);
        self.name_drafts();
    }
    pub fn scene(&mut self, s: Scene) {
        match s {
            Scene::Use(i) => self.set(move |c| {
                c.profiles.back = None;
                c.use_profile(i)
            }),
            Scene::AddProfile => {
                let name = format!("{} {}", tr("Profile"), self.st.cfg.profiles.list.len() + 1);
                self.listed(move |c| c.add_profile(name));
            }
            Scene::RemoveProfile(i) => self.listed(move |c| c.remove_profile(i)),
            Scene::Arrange(i) => self.arrange(i),
            Scene::Save(i) => self.remember(i),
            Scene::RemoveLayout(i) => {
                self.st.layout_open = None;
                self.listed(move |c| {
                    if i < c.layouts.list.len() {
                        c.layouts.list.remove(i);
                    }
                })
            }
            Scene::Places(i) => {
                self.st.layout_open = if self.st.layout_open == Some(i) { None } else { Some(i) };
                self.dirty |= topic::VIEW;
            }
            Scene::Translate { ask } => self.translate(ask),
        }
    }

    // Windows and their places.

    fn arrange(&mut self, i: usize) {
        self.close(false);
        let Some(l) = self.st.cfg.layouts.list.get(i).filter(|l| !l.places.is_empty()) else { return };
        // Only the last one that was asked for goes on.
        self.arranging.store(true, SeqCst);
        self.arranging = Arc::new(AtomicBool::new(false));
        if self.run.hands_off {
            return;
        }
        let (places, alone, over, link) = (l.places.clone(), self.st.cfg.layouts.alone, self.arranging.clone(), self.link.clone());
        util::thread("layout", move || link.send(Msg::Arranged(layouts::apply(&places, alone, &over))));
    }
    /// Remember where the windows are, as a new layout or in place of one.
    fn remember(&mut self, i: Option<usize>) {
        self.windows();
        let st = &self.st;
        let list = st.wins.iter().filter(|w| !w.minimized).filter_map(|w| {
            let id = st.owner.get(&w.hwnd)?.clone();
            let name = st.app_name(&id);
            Some((w.clone(), id, name))
        });
        let (list, link) = (list.collect(), self.link.clone());
        util::thread("layout", move || link.send(Msg::Places(i, layouts::capture(list))));
    }
    pub fn remembered(&mut self, i: Option<usize>, places: Vec<Place>) {
        if places.is_empty() {
            return self.say(tr("No open windows"), tr("Open the programs first and put them where you want them"));
        }
        let n = self.st.cfg.layouts.list.len();
        let name = format!("{} {}", tr("Layout"), n + 1);
        self.listed(move |c| match i {
            Some(i) => {
                if let Some(l) = c.layouts.list.get_mut(i) {
                    l.places = places;
                }
            }
            None => c.layouts.list.push(Layout { name, places }),
        });
        self.st.layout_open = Some(i.unwrap_or(n));
        // It wants a name, and perhaps not everything in it.
        self.open(What::Settings(Page::Scenes), None, None);
    }
    pub fn arranged(&mut self, missing: Vec<String>) {
        if !missing.is_empty() {
            self.say(tr("Some windows did not come"), &missing.join(", "));
        }
    }

    // Translating.

    /// `ask`: have an area drawn, whatever is marked.
    fn translate(&mut self, ask: bool) {
        static BUSY: AtomicBool = AtomicBool::new(false);
        if self.run.hands_off || BUSY.swap(true, SeqCst) {
            return;
        }
        // Whoever had the keyboard has what is marked.
        self.close(true);
        self.st.translation.id += 1;
        let (id, link, cfg) = (self.st.translation.id, self.link.clone(), self.st.cfg.translate.clone());
        util::thread("translate", move || {
            let tell = |s| link.send(Msg::Translation(id, s));
            let marked = if ask || !cfg.marked { None } else { read::marked() };
            let text = marked.or_else(|| {
                let r = read::region()?;
                tell(Step::Reading);
                Some(read::text_in(r))
            });
            BUSY.store(false, SeqCst);
            match text {
                None => tell(Step::Dropped),
                Some(t) if t.trim().is_empty() => tell(Step::Failed(tr("No text there that could be read").into())),
                Some(t) => {
                    tell(Step::Text(t.clone()));
                    tell(turn(&t, &cfg));
                }
            }
        });
    }
    /// The same text again, after another language or service was chosen.
    pub fn translate_again(&mut self) {
        if self.panel() != Some(&What::Translation) || self.st.translation.text.is_empty() {
            return;
        }
        self.st.translation.id += 1;
        self.st.translation.stage = Translating::Asking;
        self.dirty |= topic::VIEW;
        let (id, link, cfg, text): (u64, Link, Translate, String) = (self.st.translation.id, self.link.clone(), self.st.cfg.translate.clone(), self.st.translation.text.clone());
        util::thread("translate", move || link.send(Msg::Translation(id, turn(&text, &cfg))));
    }
    pub fn translated(&mut self, id: u64, s: Step) {
        let t = &mut self.st.translation;
        if t.id != id {
            return;
        }
        let first = matches!(s, Step::Reading | Step::Text(_)) || matches!(s, Step::Failed(_)) && t.stage == Translating::Rest;
        match s {
            Step::Dropped => return,
            Step::Reading => (t.text, t.result, t.stage) = (String::new(), String::new(), Translating::Reading),
            Step::Text(x) => (t.text, t.result, t.stage) = (x, String::new(), Translating::Asking),
            Step::Done(x) => (t.result, t.stage) = (x, Translating::Done),
            Step::Failed(x) => (t.result, t.stage) = (x, Translating::Failed),
        }
        self.dirty |= topic::VIEW;
        if first && self.panel() != Some(&What::Translation) {
            self.open(What::Translation, None, None);
        }
    }
}

/// What the services call a language.
fn code(c: &str) -> &str {
    match c {
        "pt" => "pt-BR",
        "zh-cn" => "zh-CN",
        "zh-tw" => "zh-TW",
        c => c,
    }
}
fn turn(text: &str, cfg: &Translate) -> Step {
    let to = cfg.target();
    if cfg.by == By::Claude {
        return match crate::claude::translate(text, to.name()) {
            Ok(t) => Step::Done(t),
            Err(e) => Step::Failed(e),
        };
    }
    let mut out = String::new();
    for (part, after) in translate::parts(text) {
        match web::get(&translate::address(&part, code(to.code))).map(|t| translate::answer(&t)) {
            Ok(Answer::Text(t)) => out = out + &t + after,
            Ok(Answer::Enough) => return Step::Failed(tr("The free translations of today are used up. Claude can do it too; choose it in the settings").into()),
            Ok(Answer::Failed) => return Step::Failed(tr("The translator had no answer").into()),
            Err(_) => return Step::Failed(tr("The translator cannot be reached").into()),
        }
    }
    Step::Done(out.trim().to_string())
}
