//! Outside material (Omnix gap 100): on a trip's page a button saying
//! what can come in, opening a view of its own (the user, 2026-11-17):
//! a link to fetch (its kind, a span, a name), a place to drop files,
//! and each kind's files with their licence lines. The work is
//! `fetch.rs`'s, on a thread; how far a fetch is shows in the top bar.

use super::{App, Message, blocking, tip};
use crate::fetch::{self, Kind};
use crate::library::Trip;
use crate::ui;
use iced::widget::{button, column, container, image, row, scrollable, space, text, text_input, tooltip};
use omnix::viewer::{Sound, Viewer};
use std::sync::Mutex;
use iced::{Alignment, Element, Length, Task};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone)]
pub enum OutsideMsg {
    /// The view opened from the trip's page (`Back` leaves it).
    Open,
    Url(String),
    Kind(Kind),
    From(String),
    To(String),
    Name(String),
    /// The link fetched into the trip.
    Fetch(PathBuf),
    /// A file dropped on the window, the view open: taken in.
    Dropped(PathBuf),
    /// A fetch or a take done: the files made, or why not.
    Fetched(Result<Vec<PathBuf>, String>),
    /// A dropped file taken in (a fetch may still be running: apart from
    /// it, audit 2026-11-17).
    Taken(Result<Vec<PathBuf>, String>),
    /// A screen frame while a fetch runs or the player plays.
    Tick,
    /// A stinger pack opened in Omnix to cut stingers from (gap 25d),
    /// with the trip's edit to try them on.
    CutInOmnix(PathBuf),
    /// A file picked in its column: shown in the player (none: closed).
    Show(Option<PathBuf>),
    /// It read, off the UI thread.
    Got(PathBuf, Handed),
    /// The player's ▶/⏸, its bar or waveform dragged, let go.
    Toggle,
    Scrub(f64),
    ScrubDone,
}

/// A file read for the player, handed over once.
pub enum Read {
    Video(Box<omnix::viewer::Loaded>),
    Sound(omnix::viewer::SoundLoaded),
}

#[derive(Clone)]
pub struct Handed(Arc<Mutex<Option<Result<Read, String>>>>);

impl std::fmt::Debug for Handed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Handed")
    }
}

/// What the player shows.
#[derive(Default)]
enum Preview {
    #[default]
    None,
    Reading,
    Video(Box<Viewer>),
    /// A sound, and whether it was playing when a drag paused it.
    Sound(Sound, bool),
    Picture(image::Handle),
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
    /// The trip's folders and their files, read when its page opens and
    /// after each fetch.
    pub(super) shelves: Vec<fetch::Shelf>,
    /// The view is open (over the trip's page).
    pub(super) open: bool,
    /// The file in the player, and the player.
    shown: Option<PathBuf>,
    preview: Preview,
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

    /// The player needs a screen frame: a video playing or seeking, a
    /// sound playing.
    pub fn playing(&self) -> bool {
        match &self.preview {
            Preview::Video(v) => v.busy(),
            Preview::Sound(s, _) => s.playing(),
            _ => false,
        }
    }

    /// The view left: closed, its player stopped.
    pub fn close(&mut self) {
        self.open = false;
        self.shown = None;
        self.preview = Preview::None;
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
            OutsideMsg::Open => {
                o.open = true;
                self.read_shelves();
            }
            OutsideMsg::Url(s) => o.url = s,
            OutsideMsg::Kind(k) => o.kind = Some(k),
            OutsideMsg::From(s) => o.from = s,
            OutsideMsg::To(s) => o.to = s,
            OutsideMsg::Name(s) => o.name = s,
            OutsideMsg::Tick => match &mut o.preview {
                Preview::Video(v) => v.tick(),
                Preview::Sound(s, _) => s.tick(),
                _ => {}
            },
            m @ (OutsideMsg::Show(_) | OutsideMsg::Got(..) | OutsideMsg::Toggle | OutsideMsg::Scrub(_) | OutsideMsg::ScrubDone) => return self.on_outside_player(m),
            OutsideMsg::Fetch(trip) => return self.start_fetch(trip),
            OutsideMsg::CutInOmnix(pack) => {
                let edit = self.trip_open.as_ref().and_then(|r| self.trips.iter().find(|t| &t.root == r)).and_then(|t| t.edits.first().cloned());
                match omnix::sibling::cut_stingers_in_omnix(&pack, edit.as_deref()) {
                    Ok(()) => self.notice = Some(format!("{} opened in Omnix: its Stingers tab cuts it", pack.file_name().unwrap_or_default().to_string_lossy())),
                    Err(e) => self.error = Some(e),
                }
            }
            OutsideMsg::Dropped(file) => return self.take_dropped(file),
            OutsideMsg::Fetched(result) => {
                o.running = None;
                if result.is_ok() {
                    (o.url, o.from, o.to, o.name) = Default::default();
                }
                self.came_in(result);
            }
            OutsideMsg::Taken(result) => self.came_in(result),
        }
        Task::none()
    }

    /// Files come in (or why not), said; the columns read again.
    fn came_in(&mut self, result: Result<Vec<PathBuf>, String>) {
        match result {
            Ok(files) => {
                let names: Vec<String> = files.iter().filter_map(|f| f.file_name()).map(|n| n.to_string_lossy().into_owned()).collect();
                self.notice = Some(format!("Into the trip: {}. Its licence line is in its folder's LICENSES.md.", names.join(", ")));
            }
            Err(e) => self.error = Some(e),
        }
        self.read_shelves();
    }

    /// The player: a file shown (read off the UI thread; a picture at
    /// once), played, paused, sought.
    fn on_outside_player(&mut self, msg: OutsideMsg) -> Task<Message> {
        let o = &mut self.outside;
        match (msg, &mut o.preview) {
            (OutsideMsg::Show(path), _) => {
                o.preview = Preview::None;
                o.shown = path.clone();
                let Some(path) = path else { return Task::none() };
                match fetch::kind_of(&path, None) {
                    Some(Kind::Picture) => o.preview = Preview::Picture(image::Handle::from_path(&path)),
                    Some(kind) => {
                        o.preview = Preview::Reading;
                        let p = path.clone();
                        let read = move || if kind == Kind::Video { omnix::viewer::load(&p).map(|l| Read::Video(Box::new(l))) } else { omnix::viewer::load_sound(&p).map(Read::Sound) };
                        return Task::perform(blocking(move || read().map_err(|e| format!("{e:#}"))), move |r| Message::Outside(OutsideMsg::Got(path.clone(), Handed(Arc::new(Mutex::new(Some(r)))))));
                    }
                    None => {}
                }
            }
            (OutsideMsg::Got(path, handed), _) if o.shown.as_ref() == Some(&path) => match handed.0.lock().ok().and_then(|mut x| x.take()) {
                Some(Ok(Read::Video(l))) => o.preview = Preview::Video(Box::new(Viewer::new(*l))),
                Some(Ok(Read::Sound(l))) => o.preview = Preview::Sound(Sound::new(l), false),
                Some(Err(e)) => {
                    o.preview = Preview::None;
                    self.error = Some(e);
                }
                None => {}
            },
            (OutsideMsg::Toggle, Preview::Video(v)) => v.toggle(),
            (OutsideMsg::Toggle, Preview::Sound(s, _)) => self.error = s.toggle().err(),
            (OutsideMsg::Scrub(t), Preview::Video(v)) => v.scrub(t),
            (OutsideMsg::ScrubDone, Preview::Video(v)) => v.scrub_end(),
            // A sound held while dragged (each seek would restart it), on
            // again when let go if it was playing.
            (OutsideMsg::Scrub(t), Preview::Sound(s, resume)) => {
                *resume |= s.playing();
                // Held: paused at `t` (a seek while playing would restart it).
                if s.playing() {
                    self.error = s.toggle().err();
                }
                self.error = s.seek(t).err().or(self.error.take());
            }
            (OutsideMsg::ScrubDone, Preview::Sound(s, resume)) => {
                if std::mem::take(resume) {
                    self.error = s.resume().err();
                }
            }
            _ => {}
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
        Task::perform(blocking(move || fetch::fetch(&trip, &req, |p| share.store(p.to_bits(), Ordering::Relaxed))), |r| Message::Outside(OutsideMsg::Fetched(r)))
    }

    /// A file dropped on the open trip's page: into its folder by its
    /// ending (`fetch::kind_of`); anything else said and left.
    fn take_dropped(&mut self, file: PathBuf) -> Task<Message> {
        let Some(trip) = self.trip_open.clone() else { return Task::none() };
        let chosen = self.outside.kind.unwrap_or(Kind::Video);
        Task::perform(
            blocking(move || {
                let kind = fetch::kind_for_drop(&file, chosen, omnix::sound::duration(&file).ok()).ok_or(format!("{}: not a video, sound or picture", file.file_name().unwrap_or_default().to_string_lossy()))?;
                fetch::take(&trip, &file, kind).map(|f| vec![f])
            }),
            |r| Message::Outside(OutsideMsg::Taken(r)),
        )
    }

    /// The open trip's folders counted again.
    pub(super) fn read_shelves(&mut self) {
        self.outside.shelves = self.trip_open.as_deref().map(fetch::shelves).unwrap_or_default();
    }

    /// The trip page's way in: a wide button saying what can come in, how
    /// many files there are and how many licences are left to check.
    pub(super) fn outside_button<'a>(&'a self) -> Element<'a, Message> {
        let shelves = &self.outside.shelves;
        let files: usize = shelves.iter().map(|s| s.entries.len()).sum();
        let check: usize = shelves.iter().map(fetch::Shelf::to_check).sum();
        let mut facts = format!("{} in the trip", crate::library::count(files, "file"));
        if check > 0 {
            facts.push_str(&format!(" · ⚠ {check} licence{} to check", if check == 1 { "" } else { "s" }));
        }
        let body = row![
            text("⇣").size(30),
            column![
                text("Outside material").size(17),
                text("Music, sound effects, video and pictures you didn't film: by link (YouTube and others) or dropped in, each with its licence noted").size(13),
                text(facts).size(12).style(if check > 0 { text::warning } else { text::secondary }),
            ]
            .spacing(3),
            space().width(Length::Fill),
            text("›").size(26),
        ]
        .spacing(14)
        .align_y(Alignment::Center);
        button(body).padding([12, 16]).width(Length::Fill).style(way_in).on_press(Message::Outside(OutsideMsg::Open)).into()
    }

    /// The view: the link form, the drop place, each kind's files.
    pub(super) fn outside_page<'a>(&'a self, trip: &'a Trip) -> Element<'a, Message> {
        let o = &self.outside;
        let kind = o.kind.unwrap_or(Kind::Video);
        let kinds = row(Kind::ALL.map(|k| ui::act(k.name(), if k == kind { ui::Kind::Primary } else { ui::Kind::Secondary }).on_press(Message::Outside(OutsideMsg::Kind(k))).into())).spacing(4);
        let field = |hint: &'static str, value: &'a str, on: fn(String) -> OutsideMsg| text_input(hint, value).size(15).padding(8).on_input(move |s| Message::Outside(on(s)));
        let ready = !o.busy() && !o.url.trim().is_empty();
        let go = ui::act(if o.busy() { "Fetching…" } else { "Fetch" }, ui::Kind::Primary).on_press_maybe(ready.then(|| Message::Outside(OutsideMsg::Fetch(trip.root.clone()))));
        let link = column![
            text("By link").size(17),
            // Fetch beside the link, so it stays in sight however narrow.
            row![field("a link to a video, a song, a sound or a picture", &o.url, OutsideMsg::Url).on_submit_maybe(ready.then(|| Message::Outside(OutsideMsg::Fetch(trip.root.clone())))), go].spacing(8).align_y(Alignment::Center),
            row![
                kinds,
                tip(field("from", &o.from, OutsideMsg::From).width(80), text("Only from here (0:12); empty: the start"), tooltip::Position::Bottom),
                tip(field("to", &o.to, OutsideMsg::To).width(80), text("Only to here; empty: the end"), tooltip::Position::Bottom),
                tip(field("name", &o.name, OutsideMsg::Name).width(180), text("The file's name; empty: the source's title"), tooltip::Position::Bottom),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .wrap()
            .vertical_spacing(8),
        ]
        .spacing(10);
        let drop = container(column![text("Or drop files here").size(17), text("Videos, songs, sounds and pictures from the file manager: each into its folder, pictures as PNG, a sound up to 30 s as a sound effect; a video with «Stinger pack» chosen above, into the stingers' folder").size(13).style(text::secondary)].spacing(4).align_x(Alignment::Center))
            .width(Length::Fill)
            .padding(28)
            .align_x(Alignment::Center)
            .style(drop_zone);
        let shelves = row(o.shelves.iter().map(|s| shelf(&trip.root, s, o.shown.as_deref()))).spacing(14);
        let files = column![link, drop, shelves].spacing(22).width(Length::FillPortion(3));
        match &o.shown {
            Some(path) => row![files, container(self.outside_player(path)).width(Length::FillPortion(2))].spacing(20).into(),
            None => files.max_width(1200).into(),
        }
    }

    /// The picked file in its player: a video's, a sound's waveform, a
    /// picture; its name over it, ✕ closing it.
    fn outside_player<'a>(&'a self, path: &'a std::path::Path) -> Element<'a, Message> {
        let to = |m: OutsideMsg| Message::Outside(m);
        let controls = || super::player_ui::Controls { toggle: to(OutsideMsg::Toggle), scrub: |t| Message::Outside(OutsideMsg::Scrub(t)), done: to(OutsideMsg::ScrubDone) };
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        // A stinger pack: cut into transitions in Omnix.
        let pack = Kind::StingerPack.dir(self.trip_open.as_deref().unwrap_or(std::path::Path::new(""))).join("");
        let cut = path.starts_with(&pack).then(|| tip(ui::small("→ Cut in Omnix", ui::Kind::Primary).on_press(to(OutsideMsg::CutInOmnix(path.to_path_buf()))), text("Its stingers cut into transitions there, tried on the trip's edit"), tooltip::Position::Bottom));
        let head = row![text(name).size(15), space().width(Length::Fill)].push(cut).push(ui::small("✕", ui::Kind::Quiet).on_press(to(OutsideMsg::Show(None)))).spacing(8).align_y(Alignment::Center);
        let body: Element<'a, Message> = match &self.outside.preview {
            Preview::Video(v) => super::player_ui::video(v, 300.0, controls()),
            Preview::Sound(snd, _) => super::player_ui::sound(snd, 140.0, 520.0, controls()),
            Preview::Picture(h) => image(h.clone()).height(360).into(),
            Preview::Reading => text("Opening…").size(13).style(text::secondary).into(),
            Preview::None => text("Can't be shown here").size(13).style(text::secondary).into(),
        };
        column![head, body].spacing(10).into()
    }
}

/// The way in: a card as the page's others, its frame in the accent so
/// it reads as a door; lighter under the pointer.
fn way_in(theme: &iced::Theme, status: button::Status) -> button::Style {
    let p = theme.extended_palette();
    let bg = if matches!(status, button::Status::Hovered | button::Status::Pressed) { p.background.strong.color } else { p.background.weak.color };
    button::Style { background: Some(bg.into()), text_color: p.background.base.text, border: iced::Border { color: p.primary.base.color, width: 1.5, radius: 10.0.into() }, ..Default::default() }
}

/// The file in the player, in its column: framed in the accent, its
/// lines as readable as the others'.
fn shown_entry(theme: &iced::Theme, status: button::Status) -> button::Style {
    let p = theme.extended_palette();
    button::Style { border: iced::Border { color: p.primary.strong.color, width: 1.5, radius: 4.0.into() }, ..button::text(theme, status) }
}

/// The drop place: a dashed-looking frame, as file drops are shown.
fn drop_zone(theme: &iced::Theme) -> container::Style {
    let p = theme.extended_palette();
    container::Style { border: iced::Border { color: p.background.strong.color, width: 2.0, radius: 10.0.into() }, background: Some(p.background.weak.color.scale_alpha(0.3).into()), ..Default::default() }
}

/// One kind's column: its heading (a click shows the folder), then each
/// file with its licence and whom to credit, or that they're to check.
fn shelf<'a>(root: &std::path::Path, s: &'a fetch::Shelf, shown: Option<&std::path::Path>) -> Element<'a, Message> {
    let check = if s.to_check() > 0 { format!(" · ⚠ {}", s.to_check()) } else { String::new() };
    let head = tip(ui::small(format!("{} · {}{check}", s.kind.name(), s.entries.len()), ui::Kind::Quiet).on_press(Message::ShowFolder(s.kind.dir(root))), text("Show the folder; fill in its LICENSES.md by hand"), tooltip::Position::Bottom);
    let entry = |e: &'a fetch::Entry| -> Element<'a, Message> {
        let terms = match (&e.licence, &e.credit) {
            (Some(l), Some(c)) => format!("{l} · {c}"),
            (Some(l), None) => format!("{l} · ⚠ credit to check"),
            (None, _) => "⚠ licence to check".to_owned(),
        };
        let here = e.path.is_some() && e.path.as_deref() == shown;
        let body = column![text(e.file.as_str()).size(13), text(terms).size(11).style(if e.to_check() { text::warning } else { text::secondary })].spacing(1);
        // A click shows it in the player; the one shown on a lighter ground.
        button(body).padding([2, 4]).width(Length::Fill).style(if here { shown_entry } else { button::text }).on_press_maybe(e.path.clone().map(|p| Message::Outside(OutsideMsg::Show(Some(p))))).into()
    };
    let list: Element<'a, Message> = if s.entries.is_empty() { text("none yet").size(12).style(text::secondary).into() } else { scrollable(column(s.entries.iter().map(entry)).spacing(8)).height(Length::Shrink).into() };
    column![head, list].spacing(8).width(Length::FillPortion(1)).into()
}
