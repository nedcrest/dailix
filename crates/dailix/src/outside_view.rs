//! Outside material (Omnix gap 100): on a trip's page a button saying
//! what can come in, opening a view of its own (the user, 2026-11-17):
//! a link to fetch (its kind, a span, a name), a place to drop files,
//! and each kind's files with their licence lines. The work is
//! `fetch.rs`'s, on a thread; how far a fetch is shows in the top bar.

use super::{App, Message, blocking, tip};
use crate::fetch::{self, Kind};
use crate::library::Trip;
use crate::ui;
use iced::widget::{button, column, container, image, pick_list, row, space, text, text_input, tooltip};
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
    /// The link left as typed for a moment (its keystroke's count): its
    /// qualities are looked up then, not at each key.
    Settled(u64),
    /// A link's video's heights, largest first, or why they weren't read.
    Qualities(String, Result<Vec<u32>, String>),
    /// A quality picked in the list.
    Height(Quality),
    /// The link's span and name shown or folded.
    More,
    /// The shown file's licence and credit typed, and noted.
    Licence(String),
    Credit(String),
    SaveTerms,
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
    /// The link's span and name shown (folded by default).
    more: bool,
    /// The shown file's licence and credit as typed.
    licence: String,
    credit: String,
    /// The heights the link's video comes in, for that link, or why
    /// they weren't read (Omnix gap 124); the link being looked up.
    qualities: Option<(String, Result<Vec<u32>, String>)>,
    looking: Option<String>,
    /// The height picked; none: the largest there is.
    height: Option<u32>,
    /// The link's keystrokes so far: a lookup waits for them to settle.
    typed: u64,
}

/// A height in the quality list, named as people say it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality(u32);

impl std::fmt::Display for Quality {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&fetch::quality_name(self.0))
    }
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

    /// The kind chosen: where a link fetches into and whose files show.
    fn kind(&self) -> Kind {
        self.kind.unwrap_or(Kind::Video)
    }

    /// The form's request, if its link and times read; a video at the
    /// height picked, else the best there is.
    fn request(&self) -> Result<fetch::Request, String> {
        let mut r = fetch::Request::typed(&self.url, self.kind(), (&self.from, &self.to), &self.name)?;
        r.height = self.height.filter(|_| self.kind().has_quality());
        Ok(r)
    }

    /// The heights looked up for the link as it stands now.
    fn heights(&self) -> Option<&Result<Vec<u32>, String>> {
        self.qualities.as_ref().filter(|(u, _)| u == self.url.trim()).map(|(_, r)| r)
    }

    /// The file in the player, as its folder's list has it.
    fn shown_entry(&self) -> Option<&fetch::Entry> {
        let shown = self.shown.as_ref()?;
        self.shelves.iter().flat_map(|s| &s.entries).find(|e| e.path.as_ref() == Some(shown))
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
            OutsideMsg::Url(s) => {
                (o.url, o.height) = (s, None);
                o.typed += 1;
                let typed = o.typed;
                return Task::perform(blocking(|| std::thread::sleep(std::time::Duration::from_millis(600))), move |()| Message::Outside(OutsideMsg::Settled(typed)));
            }
            OutsideMsg::Settled(typed) if typed == o.typed => return self.look_up(),
            OutsideMsg::Settled(_) => {}
            OutsideMsg::Qualities(url, result) => {
                if o.looking.as_ref() == Some(&url) {
                    o.looking = None;
                }
                o.qualities = Some((url, result));
            }
            // The largest picked is «the best there is», as unpicked.
            OutsideMsg::Height(q) => o.height = Some(q.0).filter(|&h| o.heights().and_then(|r| r.as_ref().ok()).and_then(|hs| hs.first()) != Some(&h)),
            // Another kind's files: the player's file isn't among them.
            OutsideMsg::Kind(k) if k != o.kind() => {
                o.kind = Some(k);
                (o.shown, o.preview) = (None, Preview::None);
                return self.look_up();
            }
            OutsideMsg::Kind(_) => {}
            OutsideMsg::From(s) => o.from = s,
            OutsideMsg::To(s) => o.to = s,
            OutsideMsg::Name(s) => o.name = s,
            OutsideMsg::More => o.more = !o.more,
            OutsideMsg::Licence(s) => o.licence = s,
            OutsideMsg::Credit(s) => o.credit = s,
            OutsideMsg::SaveTerms => {
                let Some(file) = o.shown.clone() else { return Task::none() };
                match fetch::set_terms(&file, &o.licence, &o.credit) {
                    Ok(()) => self.notice = Some(format!("Noted in its folder's LICENSES.md: {}", file.file_name().unwrap_or_default().to_string_lossy())),
                    Err(e) => self.error = Some(e),
                }
                self.read_shelves();
            }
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
                    (o.url, o.from, o.to, o.name, o.more) = Default::default();
                    (o.qualities, o.height) = (None, None);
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
                let e = o.shown_entry();
                (o.licence, o.credit) = (e.and_then(|e| e.licence.clone()).unwrap_or_default(), e.and_then(|e| e.credit.clone()).unwrap_or_default());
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

    /// The link's qualities asked for, off the window's thread: a video
    /// kind's web link not yet looked up.
    fn look_up(&mut self) -> Task<Message> {
        let o = &mut self.outside;
        let url = o.url.trim().to_owned();
        let link = url.starts_with("http://") || url.starts_with("https://");
        if !o.kind().has_quality() || !link || o.heights().is_some() || o.looking.as_ref() == Some(&url) {
            return Task::none();
        }
        o.looking = Some(url.clone());
        Task::perform(blocking({
            let url = url.clone();
            move || fetch::heights(&url)
        }), move |r| Message::Outside(OutsideMsg::Qualities(url.clone(), r)))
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

    /// The view (the user, 2026-11-23: the first one wasn't clear): the
    /// kinds down the left, each with its count and what's left to check;
    /// the chosen kind's place in the middle, a link to fetch into it
    /// over its files; the picked file's player and licence on the right.
    pub(super) fn outside_page<'a>(&'a self, trip: &'a Trip) -> Element<'a, Message> {
        let o = &self.outside;
        let kind = o.kind();
        let kinds = column(o.shelves.iter().map(|s| kind_entry(s, s.kind == kind))).spacing(4).width(KINDS);
        let middle = column![self.add_form(trip, kind), self.shelf_list(trip, kind)].spacing(18).width(Length::FillPortion(3));
        let right: Element<'a, Message> = match &o.shown {
            Some(path) => self.outside_player(path),
            None => text("Pick a file to play it and note its licence").size(13).style(text::secondary).into(),
        };
        row![kinds, middle, container(right).width(Length::FillPortion(2))].spacing(GAP).into()
    }

    /// The right pane's width (two fifths of what the kinds leave), so
    /// the player fits it in a narrow window.
    fn outside_pane(&self) -> f32 {
        ((self.width / self.scale - 2.0 * PAGE_PAD - KINDS - 2.0 * GAP) * 2.0 / 5.0).max(160.0)
    }

    /// A link to fetch into `kind`'s place, its span and name folded
    /// away; files dropped anywhere on the page said to come in too.
    fn add_form<'a>(&'a self, trip: &'a Trip, kind: Kind) -> Element<'a, Message> {
        let o = &self.outside;
        let to = |m: OutsideMsg| Message::Outside(m);
        let ready = !o.busy() && !o.url.trim().is_empty();
        let fetch = || ready.then(|| to(OutsideMsg::Fetch(trip.root.clone())));
        let go = ui::act(if o.busy() { "Fetching…" } else { "Fetch" }, ui::Kind::Primary).on_press_maybe(fetch());
        let link = row![text_input(link_hint(kind), &o.url).size(15).padding(8).on_input(|s| Message::Outside(OutsideMsg::Url(s))).on_submit_maybe(fetch()), go].spacing(8).align_y(Alignment::Center);
        let mut form_top: Vec<Element<'a, Message>> = vec![link.into()];
        if let Some(q) = self.quality_row() {
            form_top.push(q);
        }
        let open = o.more || !(o.from.is_empty() && o.to.is_empty() && o.name.is_empty());
        let fold = ui::small(if open { "▾ Only a part · a name" } else { "▸ Only a part · a name" }, ui::Kind::Quiet).on_press(to(OutsideMsg::More));
        let mut form = column(form_top).push(fold).spacing(8);
        if open {
            let field = |hint: &'static str, value: &'a str, on: fn(String) -> OutsideMsg, w: f32| text_input(hint, value).size(14).padding(6).width(w).on_input(move |s| Message::Outside(on(s)));
            let label = |s: &'static str| text(s).size(13).style(text::secondary);
            form = form.push(
                row![label("From"), field("the start", &o.from, OutsideMsg::From, 90.0), label("to"), field("the end", &o.to, OutsideMsg::To, 90.0), label("Name"), field("the source's title", &o.name, OutsideMsg::Name, 220.0)]
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .wrap()
                    .vertical_spacing(6),
            );
        }
        let drop = tip(text("⇣ Or drop files anywhere on this page").size(12).style(text::secondary), text(drop_hint(kind)), tooltip::Position::Bottom);
        container(form.push(drop)).padding(14).width(Length::Fill).style(drop_zone).into()
    }

    /// The link's quality: a list of its heights, the largest picked
    /// unless another is; while they're read, that; unread, the best.
    fn quality_row<'a>(&'a self) -> Option<Element<'a, Message>> {
        let o = &self.outside;
        let url = o.url.trim();
        if !o.kind().has_quality() || url.is_empty() {
            return None;
        }
        let label = text("Quality").size(13).style(text::secondary);
        let quiet = |s: String| text(s).size(12).style(text::secondary);
        let body: Element<'a, Message> = match o.heights() {
            Some(Ok(hs)) if !hs.is_empty() => {
                let picked = Quality(o.height.unwrap_or(hs[0]));
                pick_list(hs.iter().copied().map(Quality).collect::<Vec<_>>(), Some(picked), |q| Message::Outside(OutsideMsg::Height(q))).text_size(13).padding([4, 8]).into()
            }
            Some(Ok(_)) => quiet("the best there is".into()).into(),
            Some(Err(e)) => tip(quiet("the best there is".into()), text(format!("Its qualities couldn't be read: {e}")), tooltip::Position::Bottom),
            None if o.looking.as_deref() == Some(url) => quiet("looking them up…".into()).into(),
            None => return None,
        };
        Some(row![label, body].spacing(8).align_y(Alignment::Center).into())
    }

    /// `kind`'s files: its name and folder over them, each with its
    /// licence or that it's to check; the one in the player framed.
    fn shelf_list<'a>(&'a self, trip: &'a Trip, kind: Kind) -> Element<'a, Message> {
        let o = &self.outside;
        let Some(s) = o.shelves.iter().find(|s| s.kind == kind) else { return space().into() };
        let folder = tip(ui::small("Show the folder", ui::Kind::Quiet).on_press(Message::ShowFolder(kind.dir(&trip.root))), text("Its files and LICENSES.md in the file manager"), tooltip::Position::Bottom);
        let head = row![text(kind.name()).size(17), space().width(Length::Fill), folder].align_y(Alignment::Center);
        let list: Element<'a, Message> = if s.entries.is_empty() {
            text("Nothing here yet").size(13).style(text::secondary).into()
        } else {
            column(s.entries.iter().map(|e| entry(e, o.shown.as_deref()))).spacing(6).into()
        };
        column![head, list].spacing(10).into()
    }

    /// The picked file's licence and whom to credit, as typed; where it
    /// came from.
    fn terms<'a>(&'a self) -> Element<'a, Message> {
        let o = &self.outside;
        let to = |m: OutsideMsg| Message::Outside(m);
        let label = |s: &'static str| text(s).size(12).style(text::secondary);
        let from = o.shown_entry().and_then(|e| e.from.clone()).unwrap_or_default();
        column![
            label("Licence"),
            text_input("CC BY 4.0, free with credit…", &o.licence).size(14).padding(6).on_input(move |s| to(OutsideMsg::Licence(s))).on_submit(to(OutsideMsg::SaveTerms)),
            label("Credit"),
            text_input("whom to name in the credits", &o.credit).size(14).padding(6).on_input(move |s| to(OutsideMsg::Credit(s))).on_submit(to(OutsideMsg::SaveTerms)),
            row![text(from).size(11).style(text::secondary).width(Length::Fill), ui::small("Save", ui::Kind::Secondary).on_press(to(OutsideMsg::SaveTerms))].spacing(8).align_y(Alignment::Center),
        ]
        .spacing(4)
        .into()
    }

    /// The picked file in its player: a video's, a sound's waveform, a
    /// picture; its name over it, ✕ closing it.
    fn outside_player<'a>(&'a self, path: &'a std::path::Path) -> Element<'a, Message> {
        let to = |m: OutsideMsg| Message::Outside(m);
        let controls = || super::player_ui::Controls { toggle: to(OutsideMsg::Toggle), scrub: |t| Message::Outside(OutsideMsg::Scrub(t)), done: to(OutsideMsg::ScrubDone) };
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        // A stinger pack: cut into transitions in Omnix.
        let pack = Kind::StingerPack.dir(self.trip_open.as_deref().unwrap_or(std::path::Path::new(""))).join("");
        let cut = path.starts_with(&pack).then(|| tip(ui::small("→ Cut in Omnix", ui::Kind::Secondary).on_press(to(OutsideMsg::CutInOmnix(path.to_path_buf()))), text("Its stingers cut into transitions there, tried on the trip's edit"), tooltip::Position::Bottom));
        let head = row![text(name).size(15), space().width(Length::Fill)].push(cut).push(ui::small("✕", ui::Kind::Quiet).on_press(to(OutsideMsg::Show(None)))).spacing(8).align_y(Alignment::Center);
        let body: Element<'a, Message> = match &self.outside.preview {
            Preview::Video(v) => super::player_ui::video(v, (self.outside_pane() / v.aspect()).min(300.0), controls()),
            Preview::Sound(snd, _) => super::player_ui::sound(snd, 140.0, self.outside_pane().min(520.0), controls()),
            Preview::Picture(h) => image(h.clone()).width(self.outside_pane()).height(360).into(),
            Preview::Reading => text("Opening…").size(13).style(text::secondary).into(),
            Preview::None => text("Can't be shown here").size(13).style(text::secondary).into(),
        };
        column![head, body, self.terms()].spacing(12).into()
    }
}

/// The way in: a card as the page's others, its frame in the accent so
/// it reads as a door; lighter under the pointer.
fn way_in(theme: &iced::Theme, status: button::Status) -> button::Style {
    let p = theme.extended_palette();
    let bg = if matches!(status, button::Status::Hovered | button::Status::Pressed) { p.background.strong.color } else { p.background.weak.color };
    button::Style { background: Some(bg.into()), text_color: p.background.base.text, border: iced::Border { color: p.primary.base.color, width: 1.5, radius: 10.0.into() }, ..Default::default() }
}

/// The chosen kind and the file in the player: framed in the accent,
/// its lines as readable as the others'.
fn picked(theme: &iced::Theme, status: button::Status) -> button::Style {
    let p = theme.extended_palette();
    button::Style { border: iced::Border { color: p.primary.strong.color, width: 1.5, radius: 4.0.into() }, ..button::text(theme, status) }
}

/// The drop place: a dashed-looking frame, as file drops are shown.
fn drop_zone(theme: &iced::Theme) -> container::Style {
    let p = theme.extended_palette();
    container::Style { border: iced::Border { color: p.background.strong.color, width: 2.0, radius: 10.0.into() }, background: Some(p.background.weak.color.scale_alpha(0.3).into()), ..Default::default() }
}

/// The kinds' column's width, the room between the columns, the page's
/// own padding at each side.
const KINDS: f32 = 210.0;
const GAP: f32 = 24.0;
const PAGE_PAD: f32 = 16.0;

/// A kind on the left: its name, how many files, how many to check;
/// the chosen one framed in the accent.
fn kind_entry<'a>(s: &fetch::Shelf, on: bool) -> Element<'a, Message> {
    let check = s.to_check();
    let mut facts = row![text(s.kind.name()).size(14), space().width(Length::Fill), text(s.entries.len().to_string()).size(12).style(text::secondary)].spacing(6).align_y(Alignment::Center);
    if check > 0 {
        facts = facts.push(text(format!("⚠ {check}")).size(12).style(text::warning));
    }
    button(facts).padding([6, 10]).width(Length::Fill).style(if on { picked } else { button::text }).on_press(Message::Outside(OutsideMsg::Kind(s.kind))).into()
}

/// A file in the list: its name, its licence and whom to credit or
/// that they're to check; a click shows it in the player.
fn entry<'a>(e: &'a fetch::Entry, shown: Option<&std::path::Path>) -> Element<'a, Message> {
    let terms = match (&e.licence, &e.credit) {
        (Some(l), Some(c)) => format!("{l} · {c}"),
        (Some(l), None) => format!("{l} · ⚠ credit to check"),
        (None, _) => "⚠ licence to check".to_owned(),
    };
    let here = e.path.is_some() && e.path.as_deref() == shown;
    let body = column![text(e.file.as_str()).size(14), text(terms).size(11).style(if e.to_check() { text::warning } else { text::secondary })].spacing(1);
    button(body).padding([4, 8]).width(Length::Fill).style(if here { picked } else { button::text }).on_press_maybe(e.path.clone().map(|p| Message::Outside(OutsideMsg::Show(Some(p))))).into()
}

/// What a link field asks for, by the kind it fetches into.
fn link_hint(kind: Kind) -> &'static str {
    match kind {
        Kind::Video => "a link to a video (YouTube and others)",
        Kind::Music => "a link to a song: its sound is taken",
        Kind::Sfx => "a link to a sound effect",
        Kind::Picture => "a link to a picture",
        Kind::StingerPack => "a link to a video of transitions, whole",
    }
}

/// Where dropped files go, said in a hover hint.
fn drop_hint(kind: Kind) -> String {
    let mut s = "From the file manager: each into its own folder by what it is, pictures as PNG, a sound up to 30 s as a sound effect".to_owned();
    if kind == Kind::StingerPack {
        s.push_str("; a video, while Stinger pack is chosen, into the stinger packs");
    }
    s
}
