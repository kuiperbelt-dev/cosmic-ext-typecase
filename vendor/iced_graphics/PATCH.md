# iced_graphics patch

Source: `iced/graphics` of github.com/pop-os/libcosmic at the revision in the root `Cargo.lock` (b713738b).

Changes:

- `src/damage.rs`: `group` ends with `merge_close`, which keeps merging any two damage regions whose union adds at
  most `AREA_THRESHOLD` of uncovered area. Upstream merges only neighbors in distance order, so a scrolling list of
  rows leaves hundreds of separate regions and the software renderer pays a fixed cost for each.
- `src/text/paragraph.rs`: `with_spans` passes the ellipsis setting on. Upstream drops it, so rich text that is too long
  is cut without one.
- `src/lib.rs`: `#![allow(unused_imports)]`, since two imports are unused with the features the app builds with.
- `Cargo.toml`: the workspace inheritance is written out so the crate builds outside libcosmic's workspace.

Effect, 5,000 contacts scrolling in the software renderer, p95 work per frame (tools/speed-gate.sh):
scale 1 16.2 ms to 5.2 ms, scale 2 52.9 ms to 15.2 ms.

Drop this folder and the `[patch]` entry in the root `Cargo.toml` when the pinned libcosmic carries the same fixes.
