//! Outside material into a trip (Omnix gap 100): music, sound effects
//! and video by link, through yt-dlp (a program of its own, run, never
//! linked); a picture by link, which ffmpeg reads; and files dragged in.
//! Each goes into its folder of the trip, never over a file already
//! there, pictures as PNG, and gets a line in that folder's `LICENSES.md`:
//! where it came from, its licence and whom to credit, as far as the
//! source says (a licence it doesn't say is marked to check).

use crate::voice::{Res, program, run};
use dailix_sheet::footage::{PICTURE_EXT, SOUND_EXT, VIDEO_EXT};
use dailix_sheet::layout;
pub use dailix_sheet::licences::{Entry, licence_row};
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What a piece of outside material is, and so where it goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Kind {
    Video,
    Music,
    Sfx,
    Picture,
    /// A video of stingers (Omnix gap 25d): into Omnix's stingers' folder,
    /// shared by every trip, to be cut into transitions there.
    StingerPack,
}

impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Video, Kind::Music, Kind::Sfx, Kind::Picture, Kind::StingerPack];

    /// It comes as a video, in a quality to choose (`heights`).
    pub fn has_quality(self) -> bool {
        matches!(self, Kind::Video | Kind::StingerPack)
    }

    /// Its folder for trip `trip`: the trip's own for its kind, or the
    /// shared stingers' folder (within the trip only if there's no
    /// configuration folder to hold it).
    pub fn dir(self, trip: &Path) -> PathBuf {
        match self {
            Kind::Video => trip.join(layout::EXTERNAL),
            Kind::Music => trip.join(layout::MUSIC),
            Kind::Sfx => trip.join(layout::SFX),
            Kind::Picture => trip.join(layout::PICTURES),
            Kind::StingerPack => omnix::stinger::packs().unwrap_or_else(|| trip.join(layout::EXTERNAL).join("stingers")),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Video => "Video",
            Kind::Music => "Music",
            Kind::Sfx => "Sound effect",
            Kind::Picture => "Picture",
            Kind::StingerPack => "Stinger pack",
        }
    }
}

/// A sound this long or shorter, dropped in, is a sound effect; longer,
/// music.
pub const SFX_LONGEST: f64 = 30.0;

/// What a file dragged in is, by its ending; a sound by its length
/// (`duration`, unknown: music).
pub fn kind_of(path: &Path, duration: Option<f64>) -> Option<Kind> {
    let ext = path.extension()?.to_str()?.to_lowercase();
    let is = |list: &[&str]| list.contains(&ext.as_str());
    if is(VIDEO_EXT) {
        Some(Kind::Video)
    } else if is(PICTURE_EXT) || is(ALSO_PICTURES) {
        Some(Kind::Picture)
    } else if is(SOUND_EXT) {
        Some(if duration.is_some_and(|d| d <= SFX_LONGEST) { Kind::Sfx } else { Kind::Music })
    } else {
        None
    }
}

/// Pictures taken in though the bin doesn't list them: made PNG on the
/// way in.
const ALSO_PICTURES: &[&str] = &["gif"];

/// What the file at `path` is, its length read for a sound; or that it's
/// none of them (the window's drop and `dailix take` alike).
pub fn kind_of_file(path: &Path) -> Res<Kind> {
    kind_of(path, omnix::sound::duration(path).ok()).ok_or(format!("{}: not a video, sound or picture", path.file_name().unwrap_or_default().to_string_lossy()))
}

/// What a dropped file is taken in as, the form's kind `chosen` in mind:
/// a video with «Stinger pack» chosen is a pack; else as it is
/// (`kind_of`, a sound by its `duration`).
pub fn kind_for_drop(path: &Path, chosen: Kind, duration: Option<f64>) -> Option<Kind> {
    match kind_of(path, duration)? {
        Kind::Video if chosen == Kind::StingerPack => Some(Kind::StingerPack),
        k => Some(k),
    }
}

/// A time as people type it: `12`, `12.5`, `0:12`, `1:02:03`; seconds.
pub fn seconds(text: &str) -> Option<f64> {
    let parts: Vec<&str> = text.trim().split(':').map(str::trim).collect();
    let (last, whole) = parts.split_last()?;
    // Hours and minutes whole numbers; only the last part has a fraction.
    if parts.len() > 3 || whole.iter().any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let last: f64 = last.parse().ok().filter(|v: &f64| v.is_finite() && *v >= 0.0)?;
    Some(whole.iter().fold(0.0, |t, p| (t + p.parse::<f64>().unwrap_or(0.0)) * 60.0) + last)
}

/// What to fetch: a link, what it is, optionally a span of it (seconds)
/// and a name for the file (else the source's title), and for a video
/// the picture's height at most (else the best there is).
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub url: String,
    pub kind: Kind,
    pub span: (Option<f64>, Option<f64>),
    pub name: Option<String>,
    pub height: Option<u32>,
}

impl Request {
    /// A request as typed in the window: a web link; the times empty or
    /// read by `seconds`, the start before the end; an empty name none.
    pub fn typed(url: &str, kind: Kind, (from, to): (&str, &str), name: &str) -> Result<Request, String> {
        let url = url.trim();
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err("a link starts with http:// or https://".into());
        }
        let time = |t: &str| if t.trim().is_empty() { Ok(None) } else { seconds(t).map(Some).ok_or(format!("not a time: {t} (e.g. 0:12)")) };
        let span = (time(from)?, time(to)?);
        if let (Some(a), Some(b)) = span
            && a >= b
        {
            return Err(format!("{from} isn't before {to}"));
        }
        let name = Some(name.trim().to_owned()).filter(|n| !n.is_empty());
        Ok(Request { url: url.to_owned(), kind, span, name, height: None })
    }
}

/// What yt-dlp prints for each file it made: tab-separated, so a title
/// with spaces stays whole.
const PRINTED: &str = "after_move:DAILIX\t%(filepath)s\t%(license)s\t%(uploader)s\t%(webpage_url)s";

/// yt-dlp's arguments for `req` into folder `dir`: no playlist, no file
/// written over, plain file names; sound as FLAC, video as MP4 at the
/// height chosen or the best there is (the user, 2026-11-23); a span cut
/// exactly (at its frames, not the nearest keyframe).
pub fn ytdlp_args(req: &Request, dir: &Path, js: Option<&str>) -> Vec<String> {
    let name = req.name.as_deref().map(dailix_sheet::project::slug).filter(|s| !s.is_empty()).unwrap_or_else(|| "%(title).60B".to_owned());
    let mut args: Vec<String> = ["--no-playlist", "--restrict-filenames", "--no-overwrites", "--newline", "--progress"].map(str::to_owned).to_vec();
    // The folder apart from the template (audit: a parent folder with
    // «%(…)» in its name was read as one), and a stalled link gives up.
    args.extend(["-P".to_owned(), dir.to_string_lossy().into_owned(), "-o".to_owned(), format!("{name}.%(ext)s"), "--socket-timeout".to_owned(), "30".to_owned()]);
    args.extend(["--print".to_owned(), PRINTED.to_owned()]);
    // YouTube needs a JavaScript runtime; yt-dlp only looks for deno.
    if let Some(js) = js {
        args.extend(["--js-runtimes".to_owned(), js.to_owned()]);
    }
    match req.kind {
        Kind::Music | Kind::Sfx => args.extend(["-x", "--audio-format", "flac"].map(str::to_owned)),
        _ => {
            let format = req.height.map_or_else(|| "bv*+ba/b".to_owned(), |h| format!("bv*[height<={h}]+ba/b[height<={h}]/b"));
            args.extend(["-f".to_owned(), format, "--merge-output-format".to_owned(), "mp4".to_owned()]);
        }
    }
    if let (from, to) = req.span
        && (from.is_some() || to.is_some())
    {
        let to = to.map_or_else(|| "inf".to_owned(), |t| format!("{t}"));
        args.extend(["--download-sections".to_owned(), format!("*{}-{to}", from.unwrap_or(0.0)), "--force-keyframes-at-cuts".to_owned()]);
    }
    // After «--» the link is only a link, never an option (audit: a URL
    // starting with «-» from a script became one).
    args.extend(["--".to_owned(), req.url.clone()]);
    args
}

/// A file yt-dlp made, as it printed it: where, its licence and author
/// as the source gives them (none: not said), and its page.
#[derive(Clone, Debug, PartialEq)]
pub struct Got {
    pub file: PathBuf,
    pub licence: Option<String>,
    pub by: Option<String>,
    pub page: String,
}

/// A line of yt-dlp's output: a file it made (`PRINTED`), else none.
pub fn printed(line: &str) -> Option<Got> {
    let mut parts = line.trim_end().strip_prefix("DAILIX\t")?.split('\t');
    let known = |s: &str| (!s.is_empty() && s != "NA").then(|| s.to_owned());
    Some(Got { file: PathBuf::from(parts.next()?), licence: parts.next().and_then(known), by: parts.next().and_then(known), page: parts.next().unwrap_or_default().to_owned() })
}

/// How far a download is, 0 to 1, from a progress line of yt-dlp's.
pub fn progress(line: &str) -> Option<f64> {
    let rest = line.trim_start().strip_prefix("[download]")?;
    let pct = rest.split_whitespace().next()?.strip_suffix('%')?;
    pct.parse::<f64>().ok().map(|p| (p / 100.0).clamp(0.0, 1.0))
}

/// The lines added to `dir`'s `LICENSES.md`, made with its heading if
/// the trip's folders were made before it had one.
fn note_licences(trip: &Path, dir: &Path, rows: &[String]) -> Res<()> {
    let file = dir.join(layout::LICENSES);
    if !file.exists() && dir.starts_with(trip) {
        dailix_sheet::Layout::new(trip).create().map_err(|e| format!("{}: {e}", trip.display()))?;
    }
    // Each row on its own line, under a heading (the shared stingers'
    // folder heads its own): `with_row`, as `set_terms` writes.
    let text = read_list(&file)?;
    let text = rows.iter().fold(text, |t, row| dailix_sheet::licences::with_row(&t, &heading_of(dir), row));
    write_whole(&file, &text)
}

/// `file`'s licence and credit noted in its folder's `LICENSES.md`
/// (blank: to check again), written whole through a temporary file so a
/// failure leaves the old one. A file with no line gets one.
pub fn set_terms(file: &Path, licence: &str, credit: &str) -> Res<()> {
    use dailix_sheet::licences::{line_for, with_row, with_terms};
    let (Some(dir), Some(name)) = (file.parent(), file.file_name().map(|n| n.to_string_lossy().into_owned())) else { return Err(format!("{}: not a file", file.display())) };
    let list = dir.join(layout::LICENSES);
    let mut text = read_list(&list)?;
    if line_for(&text, &name).is_none() {
        text = with_row(&text, &heading_of(dir), &licence_row(&name, "noted by hand", None, None, &today()));
    }
    // Never written empty (audit 2026-11-26: a missed line wrote "").
    let new = with_terms(&text, &name, Some(licence), Some(credit)).ok_or_else(|| format!("{}: no line for {name}", list.display()))?;
    write_whole(&list, &new)
}

/// A LICENSES.md as it is, empty when there's none yet; one that can't be
/// read (not UTF-8: saved by another editor) is an error, never taken as
/// empty and written over (audit 2026-11-27).
fn read_list(list: &Path) -> Res<String> {
    match std::fs::read_to_string(list) {
        Ok(t) => Ok(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("{}: {e} — left as it is", list.display())),
    }
}

/// A LICENSES.md written whole, through a temporary file (Omnix's
/// `fsutil::replace_file`).
fn write_whole(list: &Path, text: &str) -> Res<()> {
    omnix::fsutil::replace_file(list, text.as_bytes()).map_err(|e| format!("{}: {e:#}", list.display()))
}

/// The heading a LICENSES.md made in `dir` gets: the stinger packs' in
/// their shared folder, else the kind its name says.
fn heading_of(dir: &Path) -> String {
    if omnix::stinger::packs().is_some_and(|p| p == dir) {
        return "Stinger packs".to_owned();
    }
    Kind::ALL.iter().find(|k| dir.ends_with(k.dir(Path::new("")))).map_or_else(|| "Outside material".to_owned(), |k| k.name().to_owned())
}

/// The heights `url`'s video comes in, largest first: yt-dlp asked for
/// its formats (`-J`), nothing downloaded. For the quality to choose
/// before a fetch (Omnix gap 124).
pub fn heights(url: &str) -> Res<Vec<u32>> {
    let ytdlp = program("yt-dlp").ok_or("yt-dlp isn't installed")?;
    let mut cmd = Command::new(ytdlp);
    cmd.args(["-J", "--no-playlist", "--socket-timeout", "30"]);
    if let Some(js) = ["deno", "node", "bun"].into_iter().find(|n| program(n).is_some()) {
        cmd.args(["--js-runtimes", js]);
    }
    let out = cmd.arg("--").arg(url).stdin(Stdio::null()).output().map_err(|e| format!("yt-dlp: {e}"))?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr);
        return Err(format!("yt-dlp: {}", said.lines().rev().find(|l| l.contains("ERROR")).unwrap_or("it couldn't read the link").trim()));
    }
    Ok(heights_in(&String::from_utf8_lossy(&out.stdout)))
}

/// The heights of the formats with a picture in yt-dlp's `-J` answer,
/// each once, largest first.
pub fn heights_in(json: &str) -> Vec<u32> {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let mut hs: Vec<u32> = v["formats"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f["vcodec"].as_str().is_some_and(|c| c != "none"))
        .filter_map(|f| f["height"].as_u64().and_then(|h| u32::try_from(h).ok()))
        .filter(|&h| h > 0)
        .collect();
    hs.sort_unstable_by(|a, b| b.cmp(a));
    hs.dedup();
    hs
}

/// A height as people say it: «2160p (4K)».
pub fn quality_name(height: u32) -> String {
    match height {
        2160 => "2160p (4K)".to_owned(),
        1440 => "1440p (2K)".to_owned(),
        1080 => "1080p (Full HD)".to_owned(),
        720 => "720p (HD)".to_owned(),
        h => format!("{h}p"),
    }
}

/// A name in `dir` no file has, `stem.ext`, else `stem-2.ext`, `-3`…,
/// made at once as an empty file so no other taking gets it (audit: two
/// dropped `x.wav` picked one name and one overwrote the other).
pub fn reserve(dir: &Path, stem: &str, ext: &str) -> Res<(PathBuf, std::fs::File)> {
    for n in 1.. {
        let p = dir.join(if n == 1 { format!("{stem}.{ext}") } else { format!("{stem}-{n}.{ext}") });
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(f) => return Ok((p, f)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{}: {e}", p.display())),
        }
    }
    unreachable!("some name is free")
}

/// A file's name made plain for the folder (`slug`), else `fallback`.
fn plain_stem(path: &Path, fallback: &str) -> String {
    let stem = path.file_stem().map(|s| dailix_sheet::project::slug(&s.to_string_lossy())).unwrap_or_default();
    if stem.is_empty() { fallback.to_owned() } else { stem }
}

fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// A picture read by ffmpeg (a file or a link) written as PNG over `out`
/// (reserved, empty); nothing left behind if it fails. A link that
/// stalls gives up after 30 s.
fn picture_to_png(from: &str, out: &Path) -> Res<()> {
    let mut cmd = omnix::sound::tool("ffmpeg");
    cmd.args(["-nostdin", "-y", "-loglevel", "error"]);
    if from.starts_with("http") {
        cmd.args(["-rw_timeout", "30000000"]);
    }
    cmd.args(["-i", from, "-frames:v", "1", "-update", "1"]).arg(out);
    run(cmd, "reading the picture").inspect_err(|_| {
        let _ = std::fs::remove_file(out);
    })
}

/// File `src` taken into trip `trip` as `kind`: copied (a picture as
/// PNG) under a free name, and a licence line for it saying only its
/// file's name (never where on this computer it was). The new file.
pub fn take(trip: &Path, src: &Path, kind: Kind) -> Res<PathBuf> {
    let dir = kind.dir(trip);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let ext = src.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let stem = plain_stem(src, kind.name());
    let out = if kind == Kind::Picture && ext != "png" {
        let (out, _) = reserve(&dir, &stem, "png")?;
        picture_to_png(&src.to_string_lossy(), &out)?;
        out
    } else {
        let (out, mut into) = reserve(&dir, &stem, &ext)?;
        std::fs::File::open(src).and_then(|mut from| std::io::copy(&mut from, &mut into)).map_err(|e| {
            let _ = std::fs::remove_file(&out);
            format!("{}: {e}", src.display())
        })?;
        out
    };
    let from = format!("dropped in: {}", src.file_name().unwrap_or_default().to_string_lossy());
    note_licences(trip, &dir, &[licence_row(&name_of(&out), &from, None, None, &today())])?;
    Ok(out)
}

/// The names of the files in `dir` now.
fn names_in(dir: &Path) -> std::collections::HashSet<String> {
    std::fs::read_dir(dir).map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default()
}

fn name_of(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// `req` fetched into trip `trip`, `on_progress` told how far (0 to 1);
/// the files made, each with its licence line. A picture's link is read
/// by ffmpeg; the rest by yt-dlp.
pub fn fetch(trip: &Path, req: &Request, mut on_progress: impl FnMut(f64)) -> Res<Vec<PathBuf>> {
    let dir = req.kind.dir(trip);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    if req.kind == Kind::Picture {
        let named = req.name.as_deref().map(dailix_sheet::project::slug).filter(|s| !s.is_empty());
        let stem = named.unwrap_or_else(|| plain_stem(Path::new(req.url.split(['?', '#']).next().unwrap_or_default()), "picture"));
        let (out, _) = reserve(&dir, &stem, "png")?;
        picture_to_png(&req.url, &out)?;
        note_licences(trip, &dir, &[licence_row(&name_of(&out), &req.url, None, None, &today())])?;
        on_progress(1.0);
        return Ok(vec![out]);
    }
    let ytdlp = program("yt-dlp").ok_or("yt-dlp isn't installed: it's what reads a link's video or sound (the guide's Install page says how)")?;
    let js = ["deno", "node", "bun"].into_iter().find(|n| program(n).is_some());
    let before = names_in(&dir);
    let mut child = Command::new(ytdlp)
        .args(ytdlp_args(req, &dir, js))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("yt-dlp: {e}"))?;
    let mut got = Vec::new();
    for line in std::io::BufReader::new(child.stdout.take().expect("piped")).lines().map_while(Result::ok) {
        if let Some(g) = printed(&line) {
            got.push(g);
        } else if let Some(p) = progress(&line) {
            on_progress(p);
        }
    }
    let out = child.wait_with_output().map_err(|e| format!("yt-dlp: {e}"))?;
    if !out.status.success() || got.is_empty() {
        // Half-made downloads it left go too.
        for name in names_in(&dir).difference(&before).filter(|n| n.ends_with(".part") || n.ends_with(".ytdl") || n.contains(".part-")) {
            let _ = std::fs::remove_file(dir.join(name));
        }
        let said = String::from_utf8_lossy(&out.stderr);
        let last = said.lines().rev().find(|l| l.contains("ERROR")).unwrap_or(said.lines().last().unwrap_or("nothing came of it"));
        return Err(format!("yt-dlp: {}", last.trim()));
    }
    // yt-dlp skips a name already there and says it «made» it: that file
    // is another source's, its licence line isn't this one (audit).
    if let Some(old) = got.iter().find(|g| before.contains(&name_of(&g.file))) {
        return Err(format!("{} is there already, from before: give this one a name of its own", name_of(&old.file)));
    }
    let date = today();
    let rows: Vec<String> = got.iter().map(|g| licence_row(&name_of(&g.file), if g.page.is_empty() { &req.url } else { &g.page }, g.licence.as_deref(), g.by.as_deref(), &date)).collect();
    note_licences(trip, &dir, &rows)?;
    Ok(got.into_iter().map(|g| g.file).collect())
}

/// Which column a file in kind `folder`'s folder shows in: by what it
/// is (a picture put among the videos is a picture), a sound by its
/// folder (music or effect), anything else by its folder.
pub fn kind_in(folder: Kind, path: &Path) -> Kind {
    match kind_of(path, None) {
        Some(Kind::Music | Kind::Sfx) if matches!(folder, Kind::Music | Kind::Sfx) => folder,
        Some(Kind::Video) if folder == Kind::StingerPack => folder,
        Some(k) => k,
        None => folder,
    }
}

/// One kind's files in a trip, from whichever of its outside folders
/// they're in, by name, each with its licence line (the last one for it,
/// if written twice).
#[derive(Clone, Debug, PartialEq)]
pub struct Shelf {
    pub kind: Kind,
    pub entries: Vec<Entry>,
}

impl Shelf {
    pub fn to_check(&self) -> usize {
        self.entries.iter().filter(|e| e.to_check()).count()
    }
}

/// Each kind's folder in `trip`, its files (not its LICENSES.md) with
/// their licence lines.
pub fn shelves(trip: &Path) -> Vec<Shelf> {
    let mut shelves: Vec<Shelf> = Kind::ALL.map(|kind| Shelf { kind, entries: Vec::new() }).to_vec();
    for folder in Kind::ALL {
        let dir = folder.dir(trip);
        let lines = std::fs::read_to_string(dir.join(layout::LICENSES)).unwrap_or_default();
        for path in std::fs::read_dir(&dir).map_or_else(|_| Vec::new(), |r| r.flatten().map(|e| e.path()).filter(|p| p.is_file() && p.file_name().is_some_and(|n| n != layout::LICENSES)).collect()) {
            let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let line = dailix_sheet::licences::line_for(&lines, &file);
            let entry = Entry { path: Some(path.clone()), ..line.unwrap_or(Entry { file, path: None, from: None, licence: None, credit: None }) };
            let kind = kind_in(folder, &path);
            shelves.iter_mut().find(|s| s.kind == kind).expect("every kind has a shelf").entries.push(entry);
        }
    }
    for s in &mut shelves {
        s.entries.sort_by(|a, b| a.file.cmp(&b.file));
    }
    shelves
}

#[cfg(test)]
mod tests {
    use super::*;
    use dailix_sheet::licences::licence_lines;

    #[test]
    fn a_dropped_file_goes_by_its_ending_and_a_short_sound_is_an_effect() {
        assert_eq!(kind_of(Path::new("a/ride.MOV"), None), Some(Kind::Video));
        assert_eq!(kind_of(Path::new("logo.webp"), None), Some(Kind::Picture));
        assert_eq!(kind_of(Path::new("whoosh.wav"), Some(2.0)), Some(Kind::Sfx));
        assert_eq!(kind_of(Path::new("song.mp3"), Some(180.0)), Some(Kind::Music));
        assert_eq!(kind_of(Path::new("song.mp3"), None), Some(Kind::Music));
        assert_eq!(kind_of(Path::new("notes.txt"), None), None);
    }

    #[test]
    fn times_are_read_as_people_type_them() {
        assert_eq!(seconds("12"), Some(12.0));
        assert_eq!(seconds("0:12.5"), Some(12.5));
        assert_eq!(seconds("1:02:03"), Some(3723.0));
        for bad in ["", "a", "1:2:3:4", "1.5:10", "-3"] {
            assert_eq!(seconds(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_typed_request_needs_a_web_link_and_times_in_order() {
        let r = Request::typed(" https://example.org/v ", Kind::Music, ("0:10", ""), "  ").unwrap();
        assert_eq!((r.url.as_str(), r.span, r.name), ("https://example.org/v", (Some(10.0), None), None));
        assert!(Request::typed("example.org/v", Kind::Music, ("", ""), "").is_err());
        assert!(Request::typed("https://x", Kind::Music, ("0:20", "0:10"), "").is_err());
        assert!(Request::typed("https://x", Kind::Music, ("soon", ""), "").is_err());
    }

    #[test]
    fn yt_dlp_is_asked_for_flac_or_mp4_a_span_and_a_plain_name() {
        let req = Request { url: "https://example.org/v".into(), kind: Kind::Sfx, span: (Some(12.0), Some(19.5)), name: Some("Гучний бум".into()), height: None };
        let a = ytdlp_args(&req, Path::new("/t/07_sfx"), Some("node")).join(" ");
        assert!(a.contains("-P /t/07_sfx -o huchnyi-bum.%(ext)s") && a.contains("-x --audio-format flac"), "{a}");
        assert!(a.contains("--download-sections *12-19.5 --force-keyframes-at-cuts") && a.contains("--js-runtimes node") && a.ends_with(" -- https://example.org/v"), "{a}");
        // A «link» that is an option stays a link.
        let odd = ytdlp_args(&Request { url: "--exec=touch x".into(), ..req.clone() }, Path::new("/t/07_sfx"), None);
        assert_eq!(odd[odd.len() - 2..], ["--".to_owned(), "--exec=touch x".to_owned()]);
        let video = ytdlp_args(&Request { kind: Kind::Video, span: (None, None), name: None, ..req.clone() }, Path::new("/t/06_external"), None).join(" ");
        assert!(video.contains("%(title).60B.%(ext)s") && video.contains("--merge-output-format mp4") && !video.contains("download-sections") && !video.contains("js-runtimes"), "{video}");
        assert!(video.contains("-f bv*+ba/b ") && !video.contains("height"), "the best there is: {video}");
        let pack = ytdlp_args(&Request { kind: Kind::StingerPack, span: (None, None), name: None, height: Some(1440), ..req }, Path::new("/s"), None).join(" ");
        assert!(pack.contains("bv*[height<=1440]+ba/b[height<=1440]/b") && pack.contains("--merge-output-format mp4"), "the height chosen: {pack}");
    }

    #[test]
    fn its_printed_files_and_progress_are_read() {
        let g = printed("DAILIX\t/t/07_sfx/bum.flac\tCC BY 4.0\tSome One\thttps://example.org/v\n").unwrap();
        assert_eq!((g.file, g.licence.as_deref(), g.by.as_deref(), g.page.as_str()), (PathBuf::from("/t/07_sfx/bum.flac"), Some("CC BY 4.0"), Some("Some One"), "https://example.org/v"));
        assert_eq!(printed("DAILIX\t/t/a.mp4\tNA\tNA\thttps://x").unwrap().licence, None);
        assert_eq!(printed("[download] Destination: a.mp4"), None);
        assert!(progress("[download]  45.3% of   10.00MiB at  2.00MiB/s ETA 00:03").is_some_and(|p| (p - 0.453).abs() < 1e-9));
        assert_eq!(progress("[download] Destination: a.mp4"), None);
    }

    #[test]
    fn a_dropped_video_is_a_stinger_pack_when_that_is_chosen() {
        assert_eq!(kind_for_drop(Path::new("leaks.mp4"), Kind::StingerPack, None), Some(Kind::StingerPack));
        assert_eq!(kind_for_drop(Path::new("leaks.mp4"), Kind::Music, None), Some(Kind::Video));
        assert_eq!(kind_for_drop(Path::new("whoosh.wav"), Kind::StingerPack, Some(2.0)), Some(Kind::Sfx));
        assert_eq!(kind_in(Kind::StingerPack, Path::new("leaks.mp4")), Kind::StingerPack);
    }

    #[test]
    fn a_file_shows_by_what_it_is_a_sound_by_its_folder() {
        assert_eq!(kind_in(Kind::Video, Path::new("frame.png")), Kind::Picture);
        assert_eq!(kind_in(Kind::Sfx, Path::new("long.wav")), Kind::Sfx);
        assert_eq!(kind_in(Kind::Video, Path::new("song.mp3")), Kind::Music);
        assert_eq!(kind_in(Kind::Picture, Path::new("notes.txt")), Kind::Picture);
    }

    #[test]
    fn a_dropped_file_is_copied_in_never_over_another_with_its_licence_line() {
        let trip = std::env::temp_dir().join(format!("dailix-fetch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&trip);
        std::fs::create_dir_all(&trip).unwrap();
        let src = trip.join("Ding Dong.wav");
        std::fs::write(&src, b"not really a sound").unwrap();
        let a = take(&trip, &src, Kind::Sfx).unwrap();
        let b = take(&trip, &src, Kind::Sfx).unwrap();
        assert_eq!((a.clone(), b), (trip.join("07_sfx/ding-dong.wav"), trip.join("07_sfx/ding-dong-2.wav")));
        assert_eq!(std::fs::read(&a).unwrap(), b"not really a sound");
        let notes = std::fs::read_to_string(trip.join("07_sfx/LICENSES.md")).unwrap();
        assert!(notes.starts_with("# Sound effects") && notes.contains("| `ding-dong-2.wav` | dropped in: Ding Dong.wav ("), "{notes}");
        assert!(!notes.contains(&trip.to_string_lossy().into_owned()), "no path of this computer");
        let sfx = shelves(&trip).into_iter().find(|s| s.kind == Kind::Sfx).unwrap();
        assert_eq!((sfx.entries.len(), sfx.to_check()), (2, 2));
        assert_eq!(sfx.entries[0].from.as_deref().map(|f| f.starts_with("dropped in: Ding Dong.wav")), Some(true));
        // A picture put among the videos shows with the pictures.
        std::fs::write(trip.join("06_external/frame.png"), b"png").unwrap();
        let all = shelves(&trip);
        let of = |k: Kind| all.iter().find(|s| s.kind == k).unwrap().entries.iter().map(|e| e.file.clone()).collect::<Vec<_>>();
        assert_eq!((of(Kind::Video), of(Kind::Picture)), (vec![], vec!["frame.png".to_owned()]));
        std::fs::remove_dir_all(&trip).unwrap();
    }

    #[test]
    fn two_files_dropped_at_once_with_one_name_both_stay() {
        let trip = std::env::temp_dir().join(format!("dailix-fetch-race-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&trip);
        for d in ["a", "b"] {
            std::fs::create_dir_all(trip.join(d)).unwrap();
            std::fs::write(trip.join(d).join("x.wav"), d).unwrap();
        }
        let (a, b) = std::thread::scope(|s| {
            let (ta, tb) = (s.spawn(|| take(&trip, &trip.join("a/x.wav"), Kind::Sfx).unwrap()), s.spawn(|| take(&trip, &trip.join("b/x.wav"), Kind::Sfx).unwrap()));
            (ta.join().unwrap(), tb.join().unwrap())
        });
        assert_ne!(a, b);
        let mut got = vec![std::fs::read_to_string(&a).unwrap(), std::fs::read_to_string(&b).unwrap()];
        got.sort();
        assert_eq!(got, ["a", "b"]);
        std::fs::remove_dir_all(&trip).unwrap();
    }

    #[test]
    fn a_links_heights_are_its_pictures_largest_first() {
        let json = r#"{"formats":[{"vcodec":"none","height":null},{"vcodec":"avc1","height":360},{"vcodec":"vp9","height":2160},{"vcodec":"av01","height":2160},{"vcodec":"vp9","height":1080},{"height":720}]}"#;
        assert_eq!(heights_in(json), [2160, 1080, 360], "sound only and unknown codecs left out");
        assert!(heights_in("not json").is_empty());
        assert_eq!((quality_name(2160).as_str(), quality_name(480).as_str()), ("2160p (4K)", "480p"));
    }

    #[test]
    fn noting_a_licence_never_empties_the_file_and_heads_a_new_one() {
        let dir = std::env::temp_dir().join(format!("dailix-fetch-terms2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // No LICENSES.md yet: one made with its heading.
        set_terms(&dir.join("own.flac"), "CC0", "Me").unwrap();
        let text = std::fs::read_to_string(dir.join(layout::LICENSES)).unwrap();
        assert!(text.starts_with("# ") && text.contains("| file | source |") && text.contains("| CC0 | Me |"), "{text}");
        // A last line without its newline, and a name with «|».
        std::fs::write(dir.join(layout::LICENSES), text.trim_end()).unwrap();
        set_terms(&dir.join("a|b.mp4"), "CC BY", "Some One").unwrap();
        let text = std::fs::read_to_string(dir.join(layout::LICENSES)).unwrap();
        assert!(text.contains("| CC0 | Me |\n") && licence_lines(&text).len() == 2, "{text}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_licences_file_that_cant_be_read_is_left_alone() {
        let dir = std::env::temp_dir().join(format!("dailix-fetch-cp1251-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let old = b"| `a.mp4` | \xef\xf0\xe8\xea\xeb\xe0\xe4 | CC0 | x |\n".to_vec();
        std::fs::write(dir.join(layout::LICENSES), &old).unwrap();
        assert!(set_terms(&dir.join("b.mp4"), "CC0", "Me").is_err());
        assert_eq!(std::fs::read(dir.join(layout::LICENSES)).unwrap(), old, "not written over");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_files_licence_is_noted_by_hand() {
        let dir = std::env::temp_dir().join(format!("dailix-fetch-terms-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(layout::LICENSES), format!("# Stinger packs\n\n{}", licence_row("leaks.mp4", "https://x", None, None, "2030-05-01"))).unwrap();
        set_terms(&dir.join("leaks.mp4"), "Free with credit", "Some Studio").unwrap();
        set_terms(&dir.join("own.mp4"), "", "Me").unwrap();
        let lines = licence_lines(&std::fs::read_to_string(dir.join(layout::LICENSES)).unwrap());
        assert_eq!((lines[0].licence.as_deref(), lines[0].credit.as_deref(), lines[0].from.as_deref()), (Some("Free with credit"), Some("Some Studio"), Some("https://x (2030-05-01)")));
        assert_eq!((lines[1].file.as_str(), lines[1].licence.as_deref(), lines[1].credit.as_deref()), ("own.mp4", None, Some("Me")), "a line made for it");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_dropped_picture_becomes_a_png() {
        let trip = std::env::temp_dir().join(format!("dailix-fetch-pic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&trip);
        std::fs::create_dir_all(&trip).unwrap();
        let src = trip.join("logo.jpg");
        let mut make = omnix::sound::tool("ffmpeg");
        make.args(["-nostdin", "-y", "-loglevel", "error", "-f", "lavfi", "-i", "color=red:s=32x16", "-frames:v", "1"]).arg(&src);
        run(make, "a sample").unwrap();
        let png = take(&trip, &src, Kind::Picture).unwrap();
        assert_eq!(png, trip.join("08_pictures/logo.png"));
        assert_eq!(&std::fs::read(&png).unwrap()[1..4], b"PNG");
        std::fs::remove_dir_all(&trip).unwrap();
    }
}
