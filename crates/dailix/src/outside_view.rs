//! Outside material on a trip's page (Omnix gap 100): each kind's folder
//! (its files, licence lines left to check, shown in the file manager),
//! a link to fetch (its kind, a span, a name), and files dropped on the
//! page taken in. The work is `fetch.rs`'s, on a thread; how far a fetch
//! is shows in the top bar.

use super::{App, Message, blocking, tip};
use crate::fetch::{self, Kind};
use crate::library::Trip;
use crate::ui;
use iced::widget::{column, pick_list, row, text, text_input, tooltip};
use iced::{Alignment, Element, Length, Task};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone)]
pub enum OutsideMsg {
    Url(String),
    Kind(Kind),
    From(String),
    To(String),
    Name(String),
    /// The link fetched into the trip.
    Fetch(PathBuf),
    /// Files dropped on the window, a trip's page open: taken in.
    Dropped(PathBuf),
    /// A fetch or a take done: the files made, or why not.
    Done(Result<Vec<PathBuf>, String>),
    /// A screen frame while a fetch runs: the bar's share redrawn.
    Tick,
}

impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// The fetch form as typed, and the fetch under way.
#[derive(Default)]
pub struct Outside {
    url: String,
    kind: Option<Kind>,
    from: String,
    to: String,
    name: String,
    /// How far the running fetch is (an f64's bits, 0 to 1), written by
    /// its thread; none when nothing runs.
    running: Option<Arc<AtomicU64>>,
    /// The trip folders' counts, read when its page opens and after each
    /// fetch.
    pub(super) shelves: Vec<fetch::Shelf>,
}

impl Outside {
    /// What the top bar says while a fetch runs.
    pub fn job(&self) -> Option<String> {
        let share = f64::from_bits(self.running.as_ref()?.load(Ordering::Relaxed));
        Some(format!("fetching {:.0}%", share * 100.0))
    }

    pub fn busy(&self) -> bool {
        self.running.is_some()
    }

    /// The form's request, if its link and times read.
    fn request(&self) -> Result<fetch::Request, String> {
        fetch::Request::typed(&self.url, self.kind.unwrap_or(Kind::Video), (&self.from, &self.to), &self.name)
    }
}

impl App {
    pub(super) fn on_outside(&mut self, msg: OutsideMsg) -> Task<Message> {
        let o = &mut self.outside;
        match msg {
            OutsideMsg::Url(s) => o.url = s,
            OutsideMsg::Kind(k) => o.kind = Some(k),
            OutsideMsg::From(s) => o.from = s,
            OutsideMsg::To(s) => o.to = s,
            OutsideMsg::Name(s) => o.name = s,
            OutsideMsg::Tick => {}
            OutsideMsg::Fetch(trip) => return self.start_fetch(trip),
            OutsideMsg::Dropped(file) => return self.take_dropped(file),
            OutsideMsg::Done(result) => {
                o.running = None;
                match result {
                    Ok(files) => {
                        o.url.clear();
                        o.from.clear();
                        o.to.clear();
                        o.name.clear();
                        let names: Vec<String> = files.iter().filter_map(|f| f.file_name()).map(|n| n.to_string_lossy().into_owned()).collect();
                        self.notice = Some(format!("Into the trip: {}. Its licence line is in its folder's LICENSES.md.", names.join(", ")));
                    }
                    Err(e) => self.error = Some(e),
                }
                self.read_shelves();
            }
        }
        Task::none()
    }

    fn start_fetch(&mut self, trip: PathBuf) -> Task<Message> {
        if self.outside.busy() {
            return Task::none();
        }
        let req = match self.outside.request() {
            Ok(r) => r,
            Err(e) => {
                self.error = Some(e);
                return Task::none();
            }
        };
        let share = Arc::new(AtomicU64::new(0.0f64.to_bits()));
        self.outside.running = Some(share.clone());
        Task::perform(blocking(move || fetch::fetch(&trip, &req, |p| share.store(p.to_bits(), Ordering::Relaxed))), |r| Message::Outside(OutsideMsg::Done(r)))
    }

    /// A file dropped on the open trip's page: into its folder by its
    /// ending (`fetch::kind_of`); anything else said and left.
    fn take_dropped(&mut self, file: PathBuf) -> Task<Message> {
        let Some(trip) = self.trip_open.clone() else { return Task::none() };
        Task::perform(
            blocking(move || {
                let kind = fetch::kind_of(&file, omnix::sound::duration(&file).ok()).ok_or(format!("{}: not a video, sound or picture", file.file_name().unwrap_or_default().to_string_lossy()))?;
                fetch::take(&trip, &file, kind).map(|f| vec![f])
            }),
            |r| Message::Outside(OutsideMsg::Done(r)),
        )
    }

    /// The open trip's folders counted again.
    pub(super) fn read_shelves(&mut self) {
        self.outside.shelves = self.trip_open.as_deref().map(fetch::shelves).unwrap_or_default();
    }

    /// The trip page's section: each kind's folder, then the fetch form.
    pub(super) fn trip_outside<'a>(&'a self, trip: &'a Trip) -> Element<'a, Message> {
        let o = &self.outside;
        let files: usize = o.shelves.iter().map(|s| s.files).sum();
        let mut section = column![self.fold_head("Outside material", files)].spacing(6);
        if self.trip_folded.contains("Outside material") {
            return section.into();
        }
        let shelf = |s: &fetch::Shelf| -> Element<'a, Message> {
            let check = if s.to_check > 0 { format!(" · ⚠ {} to check", s.to_check) } else { String::new() };
            let label = ui::small(format!("{} · {}{check}", s.kind.name(), s.files), ui::Kind::Quiet).on_press(Message::ShowFolder(trip.root.join(s.kind.folder())));
            tip(label, text("Show the folder: its LICENSES.md says where each file came from"), tooltip::Position::Bottom)
        };
        section = section.push(row(o.shelves.iter().map(shelf)).spacing(8));
        let field = |hint: &'static str, value: &'a str, on: fn(String) -> OutsideMsg, w: f32| text_input(hint, value).size(13).width(w).on_input(move |s| Message::Outside(on(s)));
        let ready = !o.busy() && !o.url.trim().is_empty();
        let go = ui::act(if o.busy() { "Fetching…" } else { "Fetch" }, ui::Kind::Primary).on_press_maybe(ready.then(|| Message::Outside(OutsideMsg::Fetch(trip.root.clone()))));
        let form = row![
            field("a link: a video, a song, a sound, a picture", &o.url, OutsideMsg::Url, 360.0),
            pick_list([Kind::Video, Kind::Music, Kind::Sfx, Kind::Picture], Some(o.kind.unwrap_or(Kind::Video)), |k| Message::Outside(OutsideMsg::Kind(k))).text_size(13),
            tip(field("from", &o.from, OutsideMsg::From, 64.0), text("Only from here (0:12); empty: the start"), tooltip::Position::Bottom),
            tip(field("to", &o.to, OutsideMsg::To, 64.0), text("Only to here; empty: the end"), tooltip::Position::Bottom),
            tip(field("name", &o.name, OutsideMsg::Name, 140.0), text("The file's name; empty: the source's title"), tooltip::Position::Bottom),
            tip(go, text("Into the trip's folder for its kind, with a line in its LICENSES.md; or drop files on this page"), tooltip::Position::Bottom),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        section.push(form).width(Length::Fill).into()
    }
}
