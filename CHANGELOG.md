# Changelog

## 0.2.0 — outside material, stinger packs (2026-12-01)

- **Stinger packs** (Omnix gap 25d): a fifth kind of outside material,
  fetched or dropped into a folder every trip shares, cut into
  transitions in Omnix with **→ Cut in Omnix**.
- **Outside material** (Omnix gap 100): music, sound effects and video
  by link through yt-dlp (a stretch of it if you like), pictures by
  link or dropped in as PNG, files dropped on a trip's page; each into
  its folder, never over another file, with a line in its
  `LICENSES.md` (the licence and author filled in when the source says
  them). The trip's page counts what's there and what's left to check.
  `dailix fetch` and `dailix take` by command.

- **Outside material, laid out again**: its kinds at the left, a
  player for each file, the licence and the credit filled in under it
  (a line in `LICENSES.md`, never emptying it; a list in another
  encoding is left alone); a video's link shows its qualities first, the
  largest picked (`dailix fetch --height`, `--qualities`); stinger packs
  up to 4K.

## 0.1.0 — Dailix's first release (2026-11-17)

Dailix is the contact sheet before the edit: footage from the cards
sorted into trips, the originals kept safe in an archive, a trip looked
through and its best moments chosen, then handed to
[Omnix](https://github.com/nedcrest/omnix-360-studio) as a first edit.
Built with Claude, as Omnix is ([how](https://github.com/nedcrest/omnix-360-studio/blob/main/docs/AI-DRIVEN.md)).
The guide: [Bring the footage in](https://github.com/nedcrest/omnix-360-studio/blob/main/docs/guide/tutorial-0-bring-in.md),
then [Choose in Dailix](https://github.com/nedcrest/omnix-360-studio/blob/main/docs/guide/tutorial-1-dailix.md).

### Bringing footage in

- **The TMP sorter**: what came off the cards and phones, as tiles by
  the day each was filmed; picked by click, Ctrl, Shift or the arrows;
  filed into a trip (or a new one, named by the month it was filmed)
  under its day, and into the trip's **parts** — your own groups of
  clips across days.
- **The archive**: a day's, or all of TMP's, originals copied into
  Sources by trip and day (those in no trip yet under
  `_not-in-a-trip`), each copy checked by its BLAKE3 hash; only then
  does TMP let them go, to the trash. «Remove picked from TMP», asked
  first. A bar says how far a job is.
- **How Dailix works**: the whole way in seven steps, from ☰.
- `dailix tmp list | file | archive | free`.

### Choosing

- **Trips** as cards; a trip's page with its edits, parts and days.
- **The contact sheet**: clips as tiles by day, rated with P, ?, X;
  segments marked with I and O, each with a role and a note; flags and
  moments; each day's story; a filter by rating and by part; a group of
  clips put into a part at once.
- **Cleaned voices**: a clip's sound cleaned (DeepFilterNet, if
  installed), heard against the original at one loudness, the chosen
  one used in the edit.
- **→ Omnix**: an edit of a day, the trip or a part, from the marking,
  opened in Omnix.

### Underneath

- The marking is a plain JSON file in the trip, changed only through
  checked operations (`dailix sheet apply | check | describe | schema`),
  the same ones Omnix's bin uses.
- One folder per trip, in a fixed layout both programs read.
