//! The conversations in the panel. `claude` does the asking.
use crate::app::App;
use crate::claude::{self, Said};
use crate::state::*;
use crate::ui::g;
use crate::views::topic;
use smooth_core::chat::{self, Chat, Message};
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_platform::util;

impl App {
    /// Send what is in the field.
    pub fn chat_send(&mut self) {
        let text = self.st.draft(Field::Chat).trim().to_string();
        let home = self.panel() == Some(&What::Home);
        if text.is_empty() || self.st.talk.busy.is_some() {
            // Whatever was typed waits in the field until the answer is there.
            if home {
                self.open(What::Chat, None, None);
            }
            return;
        }
        if home {
            self.st.talk.open = None;
        }
        self.st.drafts.insert(Field::Chat, TextBox::default());
        let now = util::local_now();
        let known = self.st.talk.open.filter(|id| self.st.talk.chats.iter().any(|c| c.id == *id));
        let id = known.unwrap_or_else(|| {
            let id = self.st.talk.chats.iter().map(|c| c.id).max().unwrap_or(0).max(now as u64) + 1;
            self.st.talk.chats.push(Chat { id, title: chat::title(&text), at: now, ..Default::default() });
            id
        });
        let Some(c) = self.st.talk.chats.iter_mut().find(|c| c.id == id) else { return };
        c.at = now;
        c.messages.push(Message { mine: true, text, failed: false });
        let link = self.link.clone();
        self.answer = claude::ask(c, move |s| link.send(crate::jobs::Msg::Said(id, s)));
        c.messages.push(Message::default());
        (self.st.talk.open, self.st.talk.busy, self.st.talk.first, self.st.talk.follow) = (Some(id), Some(id), 0, true);
        self.chats_changed();
        self.dirty |= topic::PILL | topic::EDIT;
        if home {
            self.open(What::Chat, None, None);
        }
    }
    pub fn chat_said(&mut self, id: u64, s: Said) {
        let mut over = true;
        let mut fault = None;
        let Some(c) = self.st.talk.chats.iter_mut().find(|c| c.id == id) else {
            // It was deleted meanwhile.
            if !matches!(s, Said::Session(_) | Said::Text(_)) {
                self.st.talk.busy = None;
                self.dirty |= topic::CHAT | topic::PILL;
            }
            return;
        };
        match s {
            Said::Session(s) => {
                c.session = s;
                return;
            }
            Said::Text(t) => {
                if let Some(m) = c.messages.last_mut() {
                    m.text = t;
                }
                over = false;
            }
            Said::Done => {}
            Said::SignedOut => fault = Some(tr("Sign in to Claude Code first. Then ask again.").to_string()),
            Said::Missing => fault = Some(tr("This needs Claude Code, which is not on this PC.").into()),
            Said::Failed(e) => fault = Some(if e.is_empty() { tr("Claude did not answer. Try again.").into() } else { e }),
        }
        if over {
            let shown = self.panel() == Some(&What::Chat) && self.st.talk.open == Some(id);
            let Some(c) = self.st.talk.chats.iter_mut().find(|c| c.id == id) else { return };
            // Stopped before the first word.
            if fault.is_none() && c.messages.last().is_some_and(|m| m.text.is_empty()) {
                c.messages.pop();
            }
            let good = fault.is_none();
            if let Some(text) = fault {
                if c.messages.last().is_some_and(|m| !m.mine && m.text.is_empty()) {
                    c.messages.pop();
                }
                c.messages.push(Message { mine: false, text, failed: true });
            }
            c.at = util::local_now();
            self.st.talk.busy = None;
            self.chats_changed();
            self.dirty |= topic::PILL;
            if !shown {
                self.brief(g::CHAT, if good { tr("Claude has answered") } else { tr("Claude did not answer") }.into(), None);
            }
        }
        self.dirty |= topic::CHAT;
        self.reveal |= self.st.talk.follow && self.panel() == Some(&What::Chat) && self.st.talk.open == Some(id);
    }
    pub fn chat_act(&mut self, a: Talk) {
        let t = &mut self.st.talk;
        match a {
            Talk::New => {
                (t.open, t.rename) = (None, None);
                self.chat_show();
            }
            Talk::Open(id) => {
                (t.open, t.rename, t.follow) = (Some(id), None, true);
                self.reveal = true;
                self.chat_show();
            }
            Talk::Stop => self.answer.stop(),
            Talk::List => self.set(|c| c.home.chat_list ^= true),
            Talk::Rename(id) => {
                let name = t.chats.iter().find(|c| c.id == id).map_or(String::new(), |c| c.title.clone());
                t.rename = Some(id);
                self.st.drafts.insert(Field::ChatName, TextBox::new(&name));
                self.set_field(Some(Field::ChatName));
            }
            Talk::Delete(id) => {
                if t.busy == Some(id) {
                    self.answer.stop();
                }
                let Some(i) = t.chats.iter().position(|c| c.id == id) else { return };
                let gone = t.chats.remove(i);
                t.open = t.open.filter(|o| *o != id);
                util::thread("forget", move || claude::forget(&gone.session));
                self.chats_changed();
            }
        }
        self.dirty |= topic::CHAT | topic::EDIT;
    }
    fn chat_show(&mut self) {
        if self.panel() != Some(&What::Chat) {
            self.open(What::Chat, None, None);
        }
        self.set_field(Some(Field::Chat));
    }
    /// The new name is in the field.
    pub fn chat_named(&mut self) {
        let name = self.st.draft(Field::ChatName).trim().to_string();
        let Some(id) = self.st.talk.rename.take() else { return };
        if let Some(c) = self.st.talk.chats.iter_mut().find(|c| c.id == id && !name.is_empty()) {
            c.title = name;
        }
        self.chats_changed();
    }
    fn chats_changed(&mut self) {
        self.unsaved.chats = true;
        self.later(crate::app::Tick::Save, 500);
        self.dirty |= topic::CHAT;
    }
    /// The wheel over the list of conversations.
    pub fn chat_wheel(&mut self, steps: i32) {
        let q = self.st.draft(Field::ChatFilter);
        let n = chat::listed(&self.st.talk.chats, q).len() + chat::listed_code(&self.st.talk.code, q).len();
        self.st.talk.first = (self.st.talk.first as i32 - steps).clamp(0, n.saturating_sub(1) as i32) as usize;
        self.dirty |= topic::CHAT;
    }
}
