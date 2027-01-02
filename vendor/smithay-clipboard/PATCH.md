# smithay-clipboard patch

Source: github.com/pop-os/smithay-clipboard, tag `sctk-0.20` (859b02c8), its `src/` and `Cargo.toml`.

Change, `src/mime.rs`: an allowed type ending in `;*` matches an offered type of that name whatever its parameters, and
the data comes back under the offered name. Upstream matches the whole string, so an app cannot ask for a type whose
parameters it does not know, such as the `;windows_formatname="..."` of a clipboard type. A `.desktop` file that names
the types an app accepts cannot hold parameters, since `;` separates its list.

Change, `src/dnd/state.rs`: a drop target's types are matched the same way, so `;*` takes a dragged type with whatever
parameters it has. A browser hands a dragged picture over as `application/octet-stream;name="..."`.

Change, `src/lib.rs`, `src/worker.rs`, `src/state.rs`, `src/wait.rs`: a load does not wait forever for the program that
owns the selection. On the window's thread it waits at most `TIME_LIMIT` in all. `load_elsewhere` loads from another
thread and gives up only after `IDLE_LIMIT` without a new byte. Upstream waits on the caller's thread with no limit, so
an owner that never answers stops the app. Each load has its own reply channel.

Change, `src/dnd/state.rs`, `load_dnd`: a dragged thing is read with the same idle limit (`IDLE_LIMIT`, by a timer of
the event loop) and with a size limit of 100 MiB. A read that fails or is stopped still finishes the offer and sends the
target its data event, with no bytes. Upstream waits for ever, grows without limit, and says nothing of a failed read.

Change, `src/dnd/state.rs`, `load_dnd`: a `text/uri-list` with no `file:` line is not the end of a drop. The next type on
the target's list that was offered is read before the offer is finished; with none, the addresses are handed over. A
browser puts a picture's web address in that list and the picture itself under another type.

Change, `src/mime.rs`, `src/dnd/state.rs`: a drop target that lists `!type` is passed over for a drag that offers
`type`. An app gives things out that should not land in it again.

Change, `src/dnd/state.rs`, `src/state.rs`, sending: a type is found without regard to capitals. GTK turns the names it
is offered into lower case and asks for them so, and a file's name stands in its type.

Change, `src/mime.rs`: `;*` passes over a named `.vcf` or `.ics` where the same drag offers `text/vcard` or
`text/calendar`. A target that takes files and text, and no cards, then gets the text.

This folder is kept once, in `cosmic-ext-parts/smithay-clipboard`. `tools/copy-to.sh --crate smithay-clipboard APP` lays
it into an app as `vendor/smithay-clipboard`.

Drop this folder and the `[patch]` entry in the root `Cargo.toml` when the pinned clipboard library can list or match
types this way.
