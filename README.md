# TubeSelect

Follow YouTube channels through public Atom feeds and download selected videos without an API key. TubeSelect uses Rust, Tauri and React.

## Install on macOS

Download the universal DMG from GitHub Releases and drag TubeSelect into Applications. Install the download tools with `brew install yt-dlp deno ffmpeg`. Open TubeSelect and select or create a database before running sync.

To run sync daily at 8 PM, add this line with `crontab -e`.

```cron
0 20 * * * PATH=/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin /Applications/TubeSelect.app/Contents/MacOS/tubeselect sync >> "$HOME/tubeselect-sync.log" 2>&1
```

## Getting started

Install Node.js, npm, Rust, `curl` and `yt-dlp` and make sure they are on your PATH. Install Deno for JavaScript support in yt-dlp and FFmpeg to merge separate audio and video streams. On macOS, run `brew install yt-dlp deno ffmpeg`.

```sh
npm ci
npm run build
cargo install --features custom-protocol --locked --path .
tubeselect
```

Use `npm run tauri dev` for development and `npm run tauri build` to build the macOS app.

On first launch, choose **Open existing** or **Create new** and enter the SQLite file path. Paths can contain spaces and start with `~/`. TubeSelect can also read the saved configuration from youtube-tui. To switch databases, run `tubeselect --configure-db`.

In **Channels**, add a channel using its UC… ID or /channel/… link and choose whether to include Shorts. Click **Refresh** to check the feeds. In **New videos**, select an MP4 quality (360p, 480p or 720p) and start the download. Use **Link** to queue a video directly. Downloads run one at a time in queue order. Errors appear next to the affected video. The database remembers discarded videos and excluded Shorts.

In **Settings**, choose a download folder. Clear the field and save to restore the default Downloads folder. The saved setting takes precedence over `YOUTUBE_DOWNLOAD_DIR`.

## Automatic updates and downloads

`tubeselect sync` updates feeds in the configured database and downloads all pending videos one at a time as MP4 files at up to 360p. It runs without opening the desktop app. If a feed or download fails, the command continues with the remaining items, reports the error on stderr and exits with a nonzero status. Failed downloads stay pending.

With the default Cargo installation, add this line using `crontab -e` to run daily at 8 PM.

```cron
0 20 * * * PATH=/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin "$HOME/.cargo/bin/tubeselect" sync >> "$HOME/tubeselect-sync.log" 2>&1
```

## Releases

For a new release, update the version in Cargo.toml and tauri.conf.json, run `npm version X.Y.Z --no-git-tag-version` with the same version and refresh Cargo.lock with `cargo check`. Commit the changes and merge into main. GitHub Actions publishes the universal DMG once per version with notes from Conventional Commits.
