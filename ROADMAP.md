# Roadmap: Antarjāla and Jñānadvāra

What is asked for, in the order it will be built. `PORTING.md` lists every Search source
file and its status; `SPEC.md` is the contract both ports follow. Each phase ends with both
ports built, tested and looked at.

## What Search really looks like in use

From Search's source (`Design.swift`, `Omnibox.swift`, `Side.swift`) and two videos of it in
use (youtube.com/watch?v=JoIGne3SQkw at 2:58, 4:32, 4:46, 5:48, 7:05, 10:32;
youtu.be/DfiDkDNOo5A at 2:08). Where these disagree with the replicas, Search wins.

- **The page is a card.** 8 px from the window's edges, 10 px corners, a faint edge and shadow,
  on the frame grey. Settings › Appearance › "The page as a card" picks **As a card** or
  **Edge to edge** from two thumbnails; "Keep the card in full screen" is separate.
- **The column's top row** holds the window lights, then back, forward and reload, dim.
- **Tabs** can be Top, Left, Right or **Icons only** (a narrow column of site icons, the lights
  and doors stacked). Across the top the strip is short, tabs about 140 px wide, the live
  one a grey pill, back/forward/reload and bookmarks at the far right.
- **The live tab says its site at rest**: the registrable domain in medium weight
  ("youtube.com", "google.com"), "Not secure" before an http page.
- **Split View** is two cards side by side with a gap and a grip between them. The two tabs
  share one rounded box in the column.
- **Glass**: the column is frosted and the desktop shows through it. "Glass style" is Frosted
  or Liquid.
- **"Always show the address bar"** puts a rounded address field at the top of the column
  (`search://settings/appearance`).
- **Settings is a tab**, not a floating panel: a page in the card at `search://settings`,
  with "Find a setting ⌘F", a section list (General, Appearance, Tabs, Browsing, Spaces &
  Pins, Passwords, Privacy, Extensions, Keyboard & Mouse, About), and grouped rows, each with
  an icon, a title, one grey line, and a switch, a segmented choice or thumbnails.
- **The foot** has two small doors at the left: home and bookmarks.
- **The field** stands centred, lifted 30 px, 560 × 50, 14 px corners, the page behind a 74%
  veil. Suggestions are a separate card 8 px below, one line a row. A refused entry shakes
  the field and reddens its edge.
- What the reviewers praise, in their words: minimalism, workspaces, built-in ad block,
  speed, split view, picture in picture, low memory, extensions, privacy, extensive settings.

## Tracks, in order (approved 5 Dec 2026)

The full plan, with reasons, lives in this file's history; each track ends in something that runs.

0. **Palette, names, icons.** Backgrounds pastel or noir, never purple (SPEC, "Background"). Rust is **Antarjāla** (`antarjala`), V is **Jñānadvāra** (`jnanadvara`), each with its icon (`icons/`). Data folders move once from `search-rs` / `search-v`. Done in Antarjāla.
1. **The look, board by board**, measured against `design/boards/` by `tools/match/` (screenshot probes; keep a change only if its board scores higher and nothing else drops). Order: side tabs, the field (with the veil test first), Split View, Settings as a tab, tabs on top and icons only, the rest of the icon set, feel (hover names, focus ring, 24 px targets, fades, High contrast).
2. **Repositories, every desktop, packages that bring what is missing, size.**
   - Private GitHub repositories `antarjala` (also home of `shared/`, SPEC, design, tools) and `jnanadvara` (a checked copy of `shared/` and SPEC).
   - macOS: built and tested by the user's Mac session. Windows: a `dockurr/windows` machine (see `../vm/`).
   - Packages, each carrying or declaring what the system lacks:
     - Windows: setup `.exe`, `.msi`, and a portable `.zip` (WebView2 bootstrapper run only when WebView2 is absent; C runtime linked in).
     - macOS: `.dmg` (Intel + Apple silicon; nothing to add, the web view is the system's).
     - Linux: AppImage (carries WebKitGTK, so it is large), `.deb`, `.rpm` (declare WebKitGTK 4.1, GTK 3, libsoup 3, libsecret, curl), and Flathub (the GNOME runtime supplies WebKitGTK).
   - A download page that offers the right package for the visitor's system first, with the others beside it.
   - Size budgets: Jñānadvāra ≤ 2.5 MB; Antarjāla ≤ 20 MB on disk, ≤ 8 MB to download.
3. **Security** (permissions, addresses, tracking, extension permissions, sandbox, supply chain; one test per rule in `SECURITY.md`).
4. **Core features equal everywhere**: ad blocking, dark mode, full Chrome extensions (a ten-extension pass list).
5. **The agent connector**: MCP over stdio, a local API and a CLI, off until switched on, per-client approval, agents in their own tab group with a Stop bar.
6. **Sync** through user-owned encrypted storage: Google Drive, OneDrive, iCloud Drive, Dropbox, SFTP, FTPS/opt-in legacy FTP, SMB, NFS, WebDAV and local folders. Vault sync is separately encrypted and opt-in after security review. Implement and validate adapters in the order in `SYNC.md`; unsupported platform routes remain explicitly unavailable.
7. **Phones**: the Rust core with a native shell each (Swift / Kotlin, the system web view).

Order of the later tracks: 5, 3, 4, 6, 7, each announced before it starts.

## Sizes (5 Dec 2026, Linux, program file only)

| Build | On disk | xz |
|---|---|---|
| Jñānadvāra | 1.84 MB (0.87 MB stripped) | 0.41 MB |
| Antarjāla release | 49.6 MB | 12.0 MB |
| Antarjāla `small` profile | 23.1 MB | 6.7 MB |

## Design rules from the reviews (5 Dec 2026)

The redesign canvas was checked against WCAG 2.1 AA and for copy. What every screen keeps to:

- **Contrast**: text at 4.5:1 or better; the edges of fields, switches and choice thumbnails
  at 3:1 (#6E6E6E on the dark card, where Search's own hairline is fainter). A "High contrast"
  switch, as Search has, adds an edge to the live tab, whose wash alone is 1.3:1.
- **Focus**: every control shows a 2 px ring when it has the keyboard, 2 px clear of its edge.
- **Targets**: at least 24 × 24 px to hit, even where the drawing is smaller (a tab's × is
  drawn at 15 px).
- **Motion**: the field's breath and shake stop when the system asks for reduced motion.
- **Errors say what happened**: a refused entry reddens the field and says "Search can't open
  that. Type a site's address, or words to search for."
- **Not colour alone**: "Not secure" is words and an open lock as well as amber; the split's
  front half has a 2 px edge.
- **Names**: every icon-only button has a spoken name and a tooltip; tabs in the icons-only
  column say their page's title.
- **Words**: buttons start with a verb ("Open as Tab", "Switch to tab", "Add", "Load");
  settings are a noun phrase with one plain line under it; the same thing has one name
  everywhere (column, never sidebar and column both; tab, never page and tab both).
