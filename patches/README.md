# Patched libraries

Copies of two libraries at the versions the app already used, taken from crates.io. The one change: every name
Apple keeps to itself is behind a feature, `apple-private`. It is on by default, so nothing changes in the usual
build. A Mac App Store build turns it off: `cargo build --release --no-default-features`.

| Library | Name | Without it |
|---|---|---|
| wry 0.57.4 | `allowsPictureInPictureMediaPlayback` | no picture in picture |
| | `drawsBackground` | a page may flash white before it loads; the colour under the page is still set |
| | `fullScreenEnabled` | nothing: only macOS before 12.3 needs it |
| | `developerExtrasEnabled`, `_inspector` (wry's own `devtools` feature) | no Inspect Page |
| gpui-fast-macos 0.1.20 | `_opaqueRectForWindowMoveWhenInTitlebar` | nothing: the app doesn't use it |
| | `_windowRestorationOptions` | a restored window may open in another Space |
| | `_zoomFill:` | a double-click on the title bar set to Fill zooms instead |
| | `_windowResizeNorthWestSouthEastCursor`, `_windowResizeNorthEastSouthWestCursor` | Apple's public cursors, from macOS 15; the arrow before |

To take a newer version: copy it here, make the same change again, and check with `strings` that a store build has
none of these names. wry is MIT or Apache 2.0, gpui-fast-macos Apache 2.0; their licences are in their folders.
