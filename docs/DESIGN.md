# How Typecase works

## Parts

- `crates/typecase-core`: everything without a window, tested on small real fonts. `scan` finds families, `group` puts the
  families of one design in a row, `sample` draws, `install` and `trash` add and delete, `catalog` and `net` talk to Google.
- `src/state.rs`: what the window shows, as plain data with tests. `src/app.rs` answers messages, `src/view.rs` draws.
- `src/pictures.rs`: threads that draw or fetch samples, and the pictures kept (64 MB at most).
- `src/viewer.rs`: the small window for a font file. `src/letters.rs`: the widget for a sample.

## Samples are pictures

The app draws each sample itself, with a font system that holds one font. The toolkit's own font system would mix up the
small file Google sends for a sample with the installed font: both have the same name. It would also keep every font
it has shown. Pictures are drawn for the real pixels of the screen and again when scale, color, text or size change. The software
renderer ignores the clip area of an image, so `letters.rs` draws long samples in a layer.

Only the rows in view, and three around them, are built and drawn. A new request replaces what still waits.

## Kinds

First by name from Google's list (`tools/gen-kinds.py` writes `data/kinds.txt`, run it before a release), then by the
font's OS/2 table, then by its name.

## Adding and deleting

- Files go to `~/.local/share/fonts/typecase/<family>/`. A file is written aside and linked into place, so no program reads
  half a font. A file of the same name is never overwritten; the same content is not added twice.
- Deleting moves files to the desktop's trash, all of them or none. Only files in the user's own font folders are touched.

## Google Fonts

Three addresses, none of which needs a key: `fonts.google.com/metadata/fonts` (the list, kept for a day),
`fonts.google.com/download/list` (the files of a family) and `fonts.googleapis.com/css2` with `text=` (a font with only the
letters of the sample). The first two are not documented and could change; then the page says there is no connection and the rest of
the app works. Fonts are taken only from `fonts.gstatic.com`. Variable files are preferred: the ready-made ones can be
split into families such as "Inter 18pt".

IPv4 is tried first: with an IPv6 address that leads nowhere each request waits for a second or more.
