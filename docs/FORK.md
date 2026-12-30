# This fork vs upstream

`origin` = AlbyToniolo-byte/Lucent-Obsidian (this fork), `upstream` = Ayoub-Yone/Lucent-Obsidian.

Choices this fork made on purpose that differ from upstream. Before merging `upstream/main`, read this list:
when an upstream change touches one of these points, **keep our choice** and take only the rest of the change.
Upstream features that make no sense here are listed under « Not taken ».

Each new fork-specific choice gets a line here in the same PR (what, where, why).

## Distribution and updates
- Updater reads **this fork's** releases and checks signatures with the key of AlbyToniolo-byte/Lucent
  (9B30C82F41CFE8DF), every 15 min (`lucent-core/src/updater.rs`, `.github/workflows/release.yml`). Never take
  upstream's feed URL or public key.
- Installer (`packaging/nsis/installer.nsi`) retires Lucent, WinGloss, WinGlass and the fork's Lucent .msi
  (macro RETIRE): Obsidian replaces the Tauri Lucent 2.x for good.
- CI builds on pull requests too (`.github/workflows/build.yml`).
- A merge on main that raises the version publishes the release by itself once `build` is green there (2026-12-21, asked
  for by the user; `release.yml`, `scripts/release-plan.sh`, `scripts/check-release.mjs`). Any other merge publishes nothing.
- Versions: the fork releases fixes of its own as the next patch (3.0.11 after upstream 3.0.10). Merging an
  upstream version not above ours takes the next free number instead, so installed copies still update.
- The first-run profile copy (`set_data_folder`) copies the database through SQLite (`VACUUM INTO`), never its
  raw -wal / -shm: a copied WAL was replayed over newer settings and brought old ones back.
- The data folder is copied from Lucent 2.x only when `%APPDATA%\lucent-obsidian` is really absent (NotFound),
  never over a file already there, and `data_dir()` falls back to `lucent-obsidian`, not `lucent`. On 2026-12-15 a
  start after sign-in ran with Lucent 2.x's settings and saved them over the user's. Each start writes the
  settings folder and theme to `exit.log`.
- `CHANGELOG.md` (Italian, one `## <version>` section per release) is built into the app: the first start of a new
  version opens Settings › About, where « What's new » lists that section (`lastSeenVersion` in the settings). Add the
  section before each release; a test fails without it.

## Look: WinGlass, not upstream's glass

- Native panels use overlay capture slots. The retired Tauri Settings capture is unused. Preserve the native
  renderer's per-window scene reuse and invalidate it on resize or font changes.

- `lucent-render` reuses blur targets and skips the bar blur for flat, opaque and hollow surfaces. Keep popup frost independent.
The UI follows the **WinGlass** fork's look. Upstream restyles of these areas are to be skipped or redone in this style:
- Settings: quiet selected tab (9 % ink fill + 2 px ink bar), Lucide line nav icons, rows on hairlines without
  cards, sidebar rgb(20,23,31) 82 % / canvas rgb(14,16,22) 96 %, type sizes of f7dca25.
- Switches and buttons flat (no glass lens, glow, accent underglow); segmented pills mark the choice by contrast,
  not accent; coloured pill outlines are a 30 % tint.
- Popups, preview card and toasts: frosted card over the live capture (second deep blur chain), eb99245.
- Type: Segoe UI Variable (Inter fallback), tabular digits, hinting ≤ 17 px; Lucide glyphs in widgets. Upstream's
  font picker (3.0.2) is taken, but Segoe UI Variable stays the default and our hinting and tabular digits apply
  to whatever font is picked (upstream turns hinting off everywhere: not taken).
- Lucent menu 540 px, 24 px corners, round start picture; LiveIsland 36 px frosted pill; one-pane widget picker.
- Theme lists are small bars over a sample desktop; glass styles apply to glass themes only (frost, refraction,
  tint inert on solid themes).

- « Clean glass » (`clean_glass`, off by default, Settings › Appearance › glass; from a video of Yadokari, 2026-12-19): the
  bar's glass as a flat sharp pane with a 10 px rim, no reflections, a rigid capsule and icons that keep up with the
  cursor (`Magnifier::brisk`). One switch over any glass style; off, every look is exactly as before.

## Lucent menu (Start)
- Its own pins (`kv.start_pins`, WinGlass `startPins` imported once); no fallback to the dock pins.
  Upstream's pin tile colours and « Pin to dock » / « Open file location » (3.0.10) are taken, but a colour is
  saved only in `kv.start_pins` (upstream's `start_pin_values` fallback to the dock pins is not).
- Option rows = WinGlass's set, each hideable (`sysmenuHidden`, WinGlass ids): Wi-Fi, Bluetooth, hotspot, sound,
  mic, night light, clear, ambiance, DND, bulge, capture, keep awake, dark theme, empty bin, screenshot, Windows
  settings (`MENU_OPTS` in `widgets/start.rs`, which also carries each option's glyph).
- Options have no box (hover only); an option that is on keeps the text colour, not the accent.
- Past 4 rows the options scroll, so the menu stays on screen (PR #24).
- Settings > « Menu Lucent » is its own page under General, a grid of tiles (glyph + name, lit = shown) rather
  than one switch per option (PR #24).
- The option rows' order is the user's: drag a tile in Settings > « Menu Lucent » (`sysmenuOrder`, ids; the
  others follow in `MENU_OPTS` order). Upstream has a fixed order.
- Right-click on an app opens the dock's glass context menu (pin / unpin, pin to dock, run as administrator,
  open location, uninstall) instead of upstream's bar of pill buttons in the header. A pin's tile colour is
  « Tile colour » in that menu, which turns into the colour list (upstream: a swatch row in the header).
- Over a virtual machine window the Windows key opens the Lucent menu and its bar, as over any app (asked for by the user,
  2026-12-24). 3.0.32–3.0.42 left the keys to the guest there, and Windows' own Start opened: do not bring that back.

## Dock and bar
- One dock at a time, following the cursor (no « dock on every screen »), 75cec24. Upstream's multi-screen
  options are not taken (see « Not taken »).
- Win+1…0 open dock apps, unread badges, attention marks (48f6e7c).
- The bar's right-click menu does not move the bar to another edge (Settings only). From upstream's version of
  that menu we take only the Start button shapes and « lock widgets ».
- « Desktop only » visibility is gone: WinGlass's « Stay visible on the desktop » replaces it.
- An always-visible bar does not follow the cursor to another screen (only with auto-hide).
- Going to another screen of the same graphics card, the bar's window moves there (`move_bar`, `Bar::move_to` / `arrive`
  in main.rs) on the first picture of its new background, instead of being made again. It first slides away where it is
  (`Bar::leave`, `App::depart`) while that background is captured, then slides in. Before (2026-12-23), a bar that was
  hidden left the capture paused: its glass came only after the 1.5 s fallback. It presents an empty picture before the jump
  (`GlassRenderer::blank`): the last one showed for a moment on the new screen, halfway up at a larger scale (2026-12-28).
- The bar's visibility rules (auto-hide, fullscreen, game mode, desktop, which screen) are the fork's: `watch.rs` is
  kept as ours on upstream merges. Upstream 3.0.13–3.0.16 changes there are not taken (see « Not taken »). Taken,
  since they live in core and fix Windows-side bugs: a live wallpaper (Wallpaper Engine, Lively) is never a fullscreen
  app; reserve space survives the taskbar coming back; desktop icons kept when the taskbar comes back.
- All screens use the shared settings and widget layout. The legacy `barsPerScreen` key still loads as false
  for compatibility with existing profiles (PR #27).

## Widgets
- Side bar (left / right): each widget has its own stacked tile (`Ui::side`, `DockWidget::side_height`, helpers in
  `widgets/column.rs`), one width for all and a height of its own; a column too tall for the screen falls back to
  one-cell tiles. A widget taken from upstream needs its side tile too.
  A 2x1 or 3x1 widget there is taller, not wider (`column::side`, two cells): `Ui::stacked*` and `Ui::lone` grow the
  icon and add the widget's name (`Ui::caption`) when the tile has that room.
- Search results: right click opens the bar's glass context menu (run as admin, open location), not pills over the results (PR #27).
- Widget tiles can show a hover label over the bar (`Ui::hint`); device batteries name the hovered device, 1x1 lists them all (PR #27).
- Music bubble strength goes down to 5 %; wheel volume replaces the title on the music tile; 1x1 shelf is 46 px (PR #26).
- Device batteries (mouse): glyph + percentage in the charge colour, tile only as wide as that; **1x1 shows the
  percentage alone** (PR #24). Razer / standard-HID mice read (fed31d2). Upstream's ring design (3.0.4) is not taken;
  its data is: Xbox pads, known charges first, « ~70% » for rough levels.
- Device batteries: for a Bluetooth device Windows' own charge wins over the raw HID report, matched by container and not
  by name (`merge_hid`). The Wi-Fi widget marks a network without internet (`internet` in the telemetry sample).
- Fork-only widgets: Steam friends (with avatars), Tapo LED strip.
- Upstream's « icons grow on hover », « dim minimized apps » and their opacity (3.0.11) sit in Widgets › Dock, not in the
  glass page; the size presets + pixel height dial replace the old « Dock height » presets under « Shape and colour ».

## Data
- A `lucent.db` that is damaged beyond reading (« not a database », « malformed ») is set aside as `lucent.db.damaged-<time>`
  with its WAL, Lucent starts with an empty one, writes it in exit.log and says so in a message box (`Db::lost`): it never
  started again before, without a word. In use, access denied or a disk error: the file is never touched.

## Search
- WinGlass palette: `#` clipboard texts, `>` command (Ctrl+Shift+Enter elevated), `timer` / `remind`, `/` files
  only, right-click « Run as administrator » / « Open file location », localized Windows Settings pages.
- The `/` file index holds the profile folders themselves too (Desktop, Documents…), not only their contents.
- Alt+Space toggles Lucent search.
- The keyboard helper forgets a held Windows key when the session is unlocked (`session_window`, win_key.rs): after Win+L
  its release is never seen, and the next tap opened Windows' Start.

## Settings
- The sidebar scrolls when the window is short; the hidden screen picker leaves no blank row; « Remove feeds »
  shows only with feeds stored (PR #24).
- Window animation style shown as playing previews.
- it: the General tab is « Dock e barra » (the long name was cut in the sidebar).
- Liquid Glass tab redone (2026-12-12): Material first (Glass / Solid colour / Black / Outline); one solid grid
  with the 2.x colours tagged « 2.x » (no « Old themes » row); glass rows (style + « Custom », frost, refraction,
  tint) only on glass; « Smoked » is the matte glass (a style always sets its own glass); « Clear mode » became
  « Bar background: one capsule / separate capsules »; « Outline » toggle (`bar_outline`, never read) removed;
  the font moved to General; « Fit » shows only with a custom Start image. Upstream changes to these rows need
  re-mapping, not a plain merge.
- Menus and flyouts (search included) take the dock's glass tint and frost (`dock_theme` in dock.rs).
- `keep_on_screen` (main.rs): every tick a dock that is slid away without being auto-hidden, or meant to be
  shown but not, is put back after 2 s; with auto-hide off at once.
- A dock window's `Resized` event is not trusted: its real size is read (`inner_size`). A stale creation size
  (1920x1059) made a rebuilt dock draw its capsule below the window: it vanished on a material switch.
- Live glass: a dock slid off every screen is not a capture failure (retried at 100 ms, no backoff). « Visible
  in captures » takes a new still on every reveal. The glass status row says why the capture is idle.
- A closing panel (Settings and every other `Panel`) is hidden and waits one DWM composition (`DwmFlush`) before
  its swapchain and window go (`Drop for Panel`, panel.rs): closed while still on screen, Settings sometimes froze
  the screen, went black ~1 s and crashed dwm.exe in udwm.dll (2026-12-21). A bar does the same (`Drop for Bar`, main.rs):
  wake from sleep, another graphics card, quit.
- Title-bar minimize hook (`min_button`, genie.rs): a window that answers HTCLOSE / HTMAXBUTTON is never taken for a
  minimize, and a guessed press makes no DWM thumbnail before the window is really minimized. The guess zone reaches
  over the left half of a 46 px close button: closing Windows Settings there left a thumbnail without properties on a
  closing window, the likely cause of the same dwm.exe crash (udwm.dll+0xe45c1, null read), still there in 3.0.35.

## Links
- README.md links to this fork’s releases so users install the matching updater. Keep upstream attribution and CREDITS.md, and omit upstream contributor lists, thanks, chat and donation links.
- Settings › About links to this fork’s GitHub (`GITHUB_URL`), with no Ko-fi, Discord or « thanks » row (upstream's bug reporters): they belong to upstream. The Lucent menu and the « Lucent links » widget have no Discord button either.

## From the Tauri Lucent fork (AlbyToniolo-byte/Lucent)
- Pins survive app updates (versioned folders, MSIX by AUMID); calendar recurrence rules; `-3^2` in the
  calculator; launched programs get a fresh environment.

- Brought back from Lucent 2.x in 3.0.28 (2026-12-18), each asked for by the user:
  - App menu: « Open file location », a browser's profiles (the menu turns into their list, as the tile colours do),
    « End task » asking in place. The middle click closes the windows like their « x »: upstream ends the process.
  - Widget menu: the size, as a list in the same menu.
  - Search: open windows by title, « kill » for hung apps (`win32/tasks.rs`; checked again when confirmed).
  - Win+X tools behind a button in the Lucent menu's footer, in the glass menu (`win32/winx.rs`, fixed ids only).
  - A file dropped on an app opens with it, when nothing dropped can be pinned (programs, shortcuts and folders pin).
  - Live Island notices (`island::Notice`): USB drives and a new track, 3 s, never in place of an update's. No track
    notice while the player floats. Only « Do not disturb » and fullscreen silence them.
  - Image from a link (downloaded once into `widget_media`, its type read from its bytes), the weather city in its
    flyout, `usb_hide_empty`.
  - A setting a widget saves itself must be listed in `take_widget_keys` (main.rs), or the running app puts it back. The
    prayer place was missing there too.
  - `dock.rs` `show_menu`: a menu taller than the room above the bar grows the window, as a flyout does.
- Looked at and left in 2.x: recent files and Bluetooth pairing, minimize / maximize in the previews, the launch bounce,
  a pinned screen, bug reports, « add an application », custom CSS (the user's choice); the app icon following the theme
  (the native Lucent has no tray icon and its windows are in neither the taskbar nor Alt+Tab: nothing would show it).

## Not taken from upstream
Decided 2026-12-12 while merging 3.0.2–3.0.8:
- « Dock on every screen » (`dock_all_monitors`), « keep the bar on the other screens during fullscreen »
  (`keep_other_screens`) and « Desktop only » (`desktop_only` row): we keep one dock following the cursor and
  « Stay visible on the desktop ».
- Moving the bar to another edge from its right-click menu.
- The device-battery rings.
- Unhinted text.

Decided 2026-12-13 while merging 3.0.11–3.0.16 (the user keeps the fork's bar behaviour):
- « Also hide over maximized windows » (`hide_on_maximized`): setting, row and watcher rule removed.
- Game mode letting a still cursor at the edge bring the bar back over a windowed game (2c31690, watch.rs).
- The reveal zone following the window's vertical span on left / right docks (c8924a8, watch.rs).
- Docks placed again after a resolution change: monitor work areas watched, a dock moved by Windows put back
  (7b0d3bf, watch.rs / main.rs / overlay.rs). Our `keep_on_screen` covers a dock left off screen.
- The Start pin action pills rework (« Start actions wrap ») and boxed Start option cards: our glass context menu and
  boxless, scrolling options stay. The glass lens switches stay flat. The floating player keeps our pill
  (solid black since 2026-12-21, below) and transport ink (upstream's cover backdrop / lyric band and `media_ink` not taken).

Decided 2026-12-15 while merging 3.0.17:
- « Legacy mode » (`legacy_mode`, `set_legacy`, its row in the glass page): the user keeps the WinGlass look.
- Bars made again 1.5 s after a screen change (`watch::Event::Monitors(bool)`, upstream #91): `watch.rs` stays ours and
  `keep_on_screen` puts back a dock left off screen.

Decided 2026-12-17 for upstream 3.0.18–3.0.20 (fork already at its own 3.0.20, ~170 conflicts on a full merge):
- No full merge: only bug fixes that apply cleanly, cherry-picked with `-x` (670de0a, 4d71950, df2d6b6, 3834e30, 9a1fc0b,
  99563fb, 1018550, c1de5fb, 1a81bd7, 1bdd058, a353902, b9010af). `upstream/main` stays unmerged, so the next check
  still lists these commits: a later full merge sees the same changes and resolves them alike.
- Left out because they sit on upstream rewrites we have not taken (shared screen capture, per-monitor media,
  adaptive bar, Start pin bar, new Win key helper): 800faf9 SMTC wake, 37d6152 two-GPU live glass, ee70286, d5d5f1e,
  ec7ae71 retry after sleep, 7d6df2c Remote Desktop session (1bdd058 covers unlock / RDP / screen change), d316bff,
  bc8261b, dda6ada, 064fdfa, 2a78586. 2ed8cf3 is already in the fork (« Resized not trusted »).
- Upstream features of 3.0.18–3.0.20 (notch pages, taken on 2026-12-21 below; jump lists, Start tools menu, bar text colour, dock presets,
  bounce, lyric line, Hebrew…) not taken for now.

Decided 2026-12-18 for upstream 3.0.21 (a full merge gives ~200 conflicts in 38 files):
- From now on upstream is looked at only for important features and for bugs the fork has too. No full merges: fixes are
  cherry-picked or adapted by hand.
- Taken, adapted: Lucent restarts on the graphics card once it is back after a driver update (cd66e92, without its eco
  mode switch); toasts stay at the bar's resting place, the elapsed time follows the seek thumb, hidden icons of WPF-UI
  apps and the second half of a double click (parts of fe9109e); hidden icons of Qt 6, Tailscale and H.NotifyIcon apps
  (the `tray_icons.rs` part of c311f99, which fe9109e builds on).
- Not taken: the accent switches (ours stay flat) and Win+digit (the fork has its own) of fe9109e; the locked notch and
  its padlock (3274d80, 6007da4). The notch's pages came later (2026-12-21, below), still without the lock.

Decided 2026-12-19 for upstream 3.0.22 (up to b3cb750):
- Taken with `cherry-pick -x`, bugs the fork had too: only the Genie style holds the dock's redraws (b6b36d1, 38ae816,
  keeping our `backdrop_pending` rule); a pinned shortcut with no readable program takes its app's windows (449aacf); the
  still of « Visible in captures » is taken again once the Windows taskbar is gone (ff7a47c); a hidden icon that
  answers no click opens its own app (710e1ef, without upstream's rule for services, which the fork does not have).
- Left for the user to decide: the bar shown twice for a frame when a menu makes its window taller (d7ca104, our `draw`
  and `layout` differ); open panels following « Visible in captures » and that option no longer ending after 5 min (60cd011).
- Not taken: the locked notch's buttons (7ebf75d), as the locked notch itself; volume, battery and date on a side bar
  (5f147f0): the fork's own side tiles cover every widget, and leave the floating ones alone.

Decided 2026-12-20 for de5c7e7 (upstream #92, after 3.0.22):
- Taken with `cherry-pick -x`, in part: a hidden icon the tray host never heard is asked again at the click, and up to
  1.5 s is given to its answer, so the click reaches the app's own handler.
- Not taken: leaving out other sessions' processes. Upstream lists processes that hide their path by file name; the fork
  skips them (`processes` in `tray_icons.rs`), so a service gives no dead icon here.

Decided 2026-12-21 for upstream 3.0.23–be07a41:
- Taken by hand, only their microphone parts, bugs the fork's « Micro » widget had too: apps in use read from the live
  capture sessions, and a registry entry counts only while its exe runs (ea58919: Windows 11 build 26300 stopped updating
  the registry, a closed app stayed « in use »); mute also mutes each listening app's capture session, given back when Lucent
  quits (be07a41: some USB microphones ignore the Windows switch). The notch, call chip, AI chat and version parts are not taken.
Decided 2026-12-21, asked for by the user: « Show the bar in screenshots » (`screenshot_dock`, upstream 31d5bc6) adapted by
hand: the fork's key helper uses bit 16 (`KEYS_SCREENSHOT`) and keeps `admin_keys::PROTOCOL` at 1, so an administrator
copy already installed is not retired; it ignores the bit, and only the Snipping Tool watcher holds the shot over admin
apps. Frames read during a shot are skipped but still released (the fork releases them at the end of each loop). The row
shows on glass themes only, without « Visible in captures ».
Decided 2026-12-21, asked for by the user (« Pagine e chip »): upstream's notch with pages, taken by hand up to be07a41
(`pinned.rs` from upstream, reduced). Taken: widgets dropped on the notch become pages side by side, dragged along the row,
a right-click takes the one under the cursor back to the dock; the notification hub as a built-in page (`pinned::hub`,
added once to an older notch, `notch_hub_added`); the closed pill with back / play-pause / forward, the sung line (only
with « show lyrics »), unread count, the call chip (time + mute) and the battery; the open header with the widgets / shelf
tabs, every app's volume (`widgets::audio::app_rows`, shared with the volume flyout) and Settings; the wheel sets the
player's volume; text fields in a page take the keyboard. Kept ours: the notch stays black with the blurred cover under a
veil (upstream: the bar's colour and glass); the battery chip is the fork's ring and colours. Not taken: the locked notch
and its padlock / mouse hook, the notch over games (opening on a click only, glass there, cursor lock), the calendar's
large view (its page shows the flyout), « ai-chat » on the desktop.
Decided 2026-12-21, asked for by the user: the media widget pulled off the bar (`island.rs`) stays on screen with nothing
playing (« Nothing playing ») instead of vanishing until the next track (`Island::floating`), and it is solid black like
the notch on every theme (upstream: hidden without a track, the bar's glass). The large player keeps the blurred cover.
Decided 2026-12-21, asked for by the user: OBS alone on the microphone is not a call for the notch's chip (`pinned::in_call`),
as the user runs the voice through OBS filters all day; the microphone widget still names it (upstream: any app counts).
Decided 2026-12-21, asked for by the user: the closed notch is as wide as what it shows (`pinned::rest_width`), so it looks
centred too; paused, its three bars become dots in the same place, and a short lyrics line sits in the middle of its room
(upstream: a fixed 230 px pill).

Decided 2026-12-23 for upstream 3.0.26 (eebff95):
- Taken by hand, two bugs the fork's « App Folder » widget had too (`folder.rs`, `add_list`): a search without a match says
  so instead of « Loading », and a click on the search field no longer picks the row scrolled under it. Ours checks where
  the button was released, not the cursor (upstream): Space / Enter still picks a row wherever the mouse rests.
- Left for the user to decide: « Modes » in the Start menu (`modes.rs`). Not taken: the game's cursor lock given back while
  the mouse rests on the notch, as the notch over games itself.

Decided 2026-12-23, asked for by the user: the « AI Chat » widget (`widgets/chat.rs`, `providers/chat.rs`, `run_cli_io`), from
upstream up to dd79f28, by hand. The user had never been asked when it was left out on 2026-12-21. Ours: a side bar tile (the
icon alone), no MiniMax (the fork has no MiniMax account), the gear opens Settings › Accounts (no « AI Chat » tab), where the
Gemini and OpenRouter keys can be removed, DeepSeek's paid key is not called free, and `agy` runs
without `--disable-slash-commands`, which turned its read-only mode off (upstream). Not taken: the chat as a desktop card.

Decided 2026-12-23, asked for by the user: local models in the AI Chat and Lucent's settings changed from it
(`providers/local_ai.rs`, `settings/ask.rs`, `chat:set` in main.rs). Written for the fork: it uses a server already running on
this PC, by its OpenAI-style API on the default port of llama.cpp (the user's), Ollama or LM Studio. Not taken from upstream:
installing Ollama, downloading models, the speed estimate, the « AI Chat » settings page. Only a model whose name says 14B or
more sees the settings; smaller ones only talk (upstream gives them a short list to pick from). Never offered: administrator
rights, the other apps' sign-ins, the Windows taskbar. One « Undo » takes the whole answer back.

Decided 2026-12-23 for upstream 3.0.26–dd79f28 (after 3.0.28), asked for by the user: only bugs the fork had too.
- Taken with `cherry-pick -x`: programs named « … Uninstaller » in the search (f606e0e), a closed Store app on the
  microphone (e1c2be0), a closed player's track (a32fea4, also on our floating card, which outlives the track), desktop icons
  kept through « Reserve space » (b48b3ae), cards carried by hand off the bar (7cb516e).
- Adapted by hand: AI limits named by their length and per model (fdbbbf2), the clicked Settings page lit at once (dd79f28),
  steady hidden icons (aa1e39f), a Start folder that scrolls past two rows of our full-width panel (cdc59aa), clickable
  tray icons remembered across restarts (234358b, in `lucent-obsidian`, upstream writes in `lucent`), timers ending while the
  bar is hidden (dd3b394: they wait only behind a fullscreen app, as our toasts do show in game mode).
- Not taken: one tray icon per program (rest of b48b3ae, 04a25f9, a84cd83): the fork lists no process that hides its path.
- Left for the user to decide: timers kept across restarts (f0f76e1), the volume on a glass drop (c322c2b, its key bit is
  our `KEYS_SCREENSHOT`), a hidden icon's right click opening the app's own menu (473fbea, 2784bd3, 727cb83).

Decided 2026-12-24 for upstream dd79f28–d1520d4:
- Taken with `cherry-pick -x`, a bug the fork had too: Open-Meteo was asked at each poll with no weather widget on screen
  (3838c8f).
- Taken on 2026-12-28, asked for by the user: lyrics lit word by word (4ad70c8), in the media tile, the notch and the floating
  player. Not taken: its caption outside the bar, which the fork does not have.
- Not taken: the lyrics line centred in the small player (18c23c3), pinned limits and service colours on the AI usage tile
  (21b8171).

Decided 2026-12-25 for upstream d1520d4–5f9bad1 (3.0.29):
- Taken with `cherry-pick -x`, bugs the fork had too: the guardian could not read Lucent's exit code, so each crash was logged
  as 0x0, and the wake from sleep is asked for on Modern Standby laptops (6290c21, keeping our single window hook); a pinned
  Python app (`.pyw`) opens its script instead of the bare interpreter (889ed46, without upstream's clean-up of old pin
  targets in `load_pins` and its `focus_existing`, which the fork does not have).
- Not taken (the user's choice, 2026-12-28): the AI usage tile's columns that widen with its text on a big bar (part of c48d8d3, `tier_row`
  in `widgets/ai.rs`), as the rest of that commit restyles the bar.
- Not taken: larger, closer app icons (rest of c48d8d3), icons growing in a wave and bouncing while their app opens (7a0ca20,
  5f9bad1).

Decided 2026-12-19, battery tiles (ours, at the user's request):
- The PC's battery and the device batteries are charge rings with the device drawn inside (`Ui::ring`, `Quad::arc` in
  `ui.wgsl`), on the bar, the side bar and in the flyouts; upstream keeps an icon and a bar. Same colours: blue charging,
  green over 50 %, yellow over 20 %, else red, now on the PC's battery too.

Decided 2026-12-28 for upstream 3.0.30 (d78f438), asked for by the user: Lucent Stage and the lyrics services, by hand.
- Taken: `stage.rs` with its page, `lyric_sources.rs`, `clip.rs`, `mood.rs`, `queue.rs`, shuffle / repeat of the media session, and
  the words lit one by one (4ad70c8), which most of the new services time. With them, two bugs
  the fork had: a late answer hid the playing song's words, and « no lyrics » was kept until a restart.
- Ours: a click on the music tile still opens its flyout (upstream: Stage); Stage opens from a button in the flyout and in the large
  floating player. The wallpaper switch is in Settings › Music (no Wallpaper tab). Everything that floats on Stage's screen steps
  back, on any screen (`watch::Event::Stage`, `sync_stage`), as the fork's floating windows stay over fullscreen apps. The bar, the
  notch and the floating player share one lyrics request (`ask_lyrics`, `Act::Lyrics`).
- WebView2 is used by Stage only, on its own thread, and gone when it closes: the bar stays native.
- Left for the user to decide: saved AI chats, dictation, long toasts on several lines, a title or cover lost on pause
  (`media_smtc.rs`), one read of the microphone sessions instead of two.
- Not taken: bar colours from the wallpaper or the lights, icon packs, the Wallpaper tab, Trending, the launch click, the notch's
  clock and eye, menus that grow out of the bar.

Decided 2026-12-31 for upstream 3.0.31–3.0.32 (abd7341, 78874cb), asked for by the user: only bugs the fork had too, all by hand,
as each version is now one commit with everything in it (about 20 and 60 conflicts). Expect the same from here on.
- Taken from 3.0.31: a player's state is read inside Windows' own change events (`SEEN`, `SessionHook` in `media_smtc.rs`), as a read
  while Windows replaced it crashed Lucent (upstream #317); a paused browser video no longer takes the music's place (`Heard`).
  Ours: the media thread still looks once a second, the events only take notes (upstream: they wake it).
- Taken from 3.0.32: one guardian only; a panic on a worker thread neither gives Windows' taskbar back nor keeps a window busy;
  no window animation from a place off every screen; an unknown Bluetooth charge (0xFF) is not 100 %; one AI limit alert per window;
  a click on an icon's rim opens it; tools sold on Steam are no games; « distance from the edge » on side bars; a pointer
  move older than the one that left the bar; names cut at 125 %. Ours: a side bar's background cannot be dragged.
- Left for the user to decide: a delayed shutdown, one icon per browser profile, the icon badges apps give Windows' taskbar
  (`ITaskbarList3`), hiding an app or a hidden icon.
- Not taken: the `watch.rs` rules (ours), Kimi usage, the divider, the bar's shortcut, a solid bar under a maximized window, the
  wallpaper's way back (no Wallpaper tab here).
