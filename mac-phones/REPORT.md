# iPhone proof and desktop on macOS (2026-12-14)

Mac mini M4, macOS 27.3 (26C60), Xcode 27.2 (27B52), cargo 1.100.0. Source: fb0a7f1, unchanged.
Simulator: iPhone 17 Pro, iOS 26.5.

- iPhone build: first try, one warning (`contentEdgeInsets` deprecated, App.swift:120). In build.log the
  checkout's own path was cut from the lines; nothing else.
- phone.test: light 29 passed, 0 failed; dark 29 passed, 0 failed.
- Desktop `cargo build --release`: builds, 5 warnings (unused code).
- Desktop self-tests: full 26/0, extensions 8/0, input 39/0, split 16/0, inspect 4/0.

## Seen
- Dark mode, first page: the page's area is empty white for about 0.3 s before its text (from a screen
  recording: white at 11.445 s, text at 11.762 s). `load` shows the web view before it has anything to
  paint. On Reload after a stopped page it is about one frame. The test page is white itself, so it was
  not measured on a dark page.
- After the page's process dies the bar shows the placeholder, not the site's name.
- Darkening a page also recolours the emoji (brown and orange face).
- Otherwise fine: text readable, bar clear of the home indicator's area and the keyboard, page below the
  Dynamic Island's area. Simulator screenshots do not draw the island or the indicator.

## Not done
- Desktop pictures at each MARK; cargo test; a real iPhone; landscape; other iOS versions.
