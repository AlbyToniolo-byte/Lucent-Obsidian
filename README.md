# Lucent Obsidian

This fork of [Lucent Obsidian](https://github.com/Ayoub-Yone/Lucent-Obsidian) replaces the Windows 10 and 11 taskbar with a glass bar written in Rust. It has its own releases and update channel. See [what differs from upstream](docs/FORK.md).

### [Download Lucent Obsidian for Windows](https://github.com/AlbyToniolo-byte/Lucent-Obsidian/releases/latest)

1. On that page, under **Assets**, click `LucentObsidian_<version>_x64-setup.exe`.
2. Verify the installer using the [SHA-256 checksum](#verify-the-download), then run it. Windows SmartScreen may show a warning because the installer is unsigned.

Press **Ctrl + Alt + Shift + R** at any time to restore the Windows taskbar.

![The music player pulled off the bar, with live lyrics](docs/player.jpg)

## What it does

- **Music on the bar.** The bar takes the colours of the cover and moves with the sound. Pull the player off the bar to place it anywhere, stretch it, and show the synced lyrics.
- **Lucent Stage.** The song that plays over the whole screen: its music video, the words as they are sung, a glass clock you can move and stretch, and what comes next. It can also sit behind the desktop icons while music plays.
- **Volume by scrolling.** Turn the wheel over an app's icon or over the music to change that app's volume only.
- **Pin by dragging.** Drag shortcuts (`.lnk` or `.url`), programs (`.exe`) or folders from the desktop or Explorer onto the bar. Release at the insertion marker to pin them. Keep the originals in place so the pins can open them.
- **File Shelf.** Drop files directly on the shelf to keep them one click away.
- **Games.** The bar hides in front of a game and gives its memory back while you play.
- **Your look.** Thirteen themes in glass, stone and plain colours, your own picture or GIF as the Start button or as an app's icon, a bar on any edge and on every screen.
- Pinned and open apps, search, calendar, weather, prayer times, system stats, clipboard history and the other widgets of Lucent.

![The themes of Lucent Obsidian](docs/themes.jpg)

## Coming from Lucent

Run the installer above to replace Lucent 2.x. If you installed Lucent from an MSI, Windows asks for administrator rights to remove it.

On first launch, Lucent Obsidian copies your settings, pinned apps, widgets and pictures only if `%APPDATA%\lucent-obsidian` does not already exist. Your original data stays in `%APPDATA%\lucent`.

## Good to know

- Windows 10 or 11, 64-bit. Live glass needs Windows 10 version 2004 or later; older builds keep a frosted surface.
- Updates: the app checks this repository's releases and installs one only when you ask for it. Each update is checked against a SHA-256 hash and a signature before it runs.
- No telemetry. Your data stays in `%APPDATA%\lucent-obsidian`.
- Lyrics are off by default: turning them on sends the artist, title, album and length of the song that plays to free lyrics services: [LRCLIB](https://lrclib.net), LyricsPlus and Unison, then Binimum, lrcmux, Kugou and NetEase when none of those has its words timed.
- Lucent Stage goes online only while it is open (its wallpaper mode is off by default). It sends the artist and the title to YouTube to find the video, which YouTube's own player shows, to the lyrics services above and to Deezer's public catalogue, and it loads fonts from Google Fonts. [SponsorBlock](https://sponsor.ajay.app) says which parts of a video are not the song: it gets the start of a hash, never the video. To show the next songs, Lucent reads the queue that Deezer, Kernl or Liner keeps on this PC, or asks Spotify or YouTube Music for the playlist that plays.
- 14 languages, Arabic and Persian right to left.

## Verify the download

Run this command in the download folder and compare the hash with the matching `.sha256` file under **Assets**.

```powershell
Get-FileHash .\LucentObsidian_*_x64-setup.exe -Algorithm SHA256
```

## Build from source

Requirements: Windows 10 or 11 x64, Rust stable (MSVC), NSIS 3 for the installer.

```powershell
cargo test --workspace
cargo run --release -p lucent-app
powershell -ExecutionPolicy Bypass -File scripts\build-release.ps1
```

The build goes to `C:\BuildCache\lucent-optimized` (see `.cargo/config.toml`).

## Antivirus transparency

An unsigned installer is sometimes flagged by one or two antivirus heuristics. These are the sensitive system APIs the app uses, and why:

| API | Why |
|---|---|
| DXGI desktop duplication, `WDA_EXCLUDEFROMCAPTURE` | The glass shows what is behind the bar. Frames stay in memory, never saved or sent. |
| `SetWinEventHook` | Know which window comes to the front, to hide the bar in front of a fullscreen game. |
| `SetWindowsHookEx` (mouse, keyboard) | The window animation on Minimize, the Windows key and Alt+Tab. Keys are never recorded. |
| `SendInput` | Paste a clipboard item, media keys, the Windows key. |
| `AddClipboardFormatListener` | Clipboard history. Copies from password managers are ignored. |

The app never reads or writes another program's memory and injects no code.

## License

[MIT](LICENSE). See [CREDITS.md](CREDITS.md).
