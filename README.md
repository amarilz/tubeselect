# TubeSelect

Follow YouTube channels through public Atom feeds and download selected videos without an API key. TubeSelect uses Rust, Tauri and React.

## Install on macOS

Build the DMG from your local checkout on macOS. Run the commands below from the repository root, where `Cargo.toml` and `package.json` are located.

### Build the universal DMG locally

1. Install [Homebrew](https://brew.sh/) and [Rust with rustup](https://rustup.rs/). If the Xcode Command Line Tools are missing, run `xcode-select --install` and finish the installation.
2. Install Node.js, npm and the download tools.

   ```sh
   brew install node yt-dlp deno ffmpeg
   ```

3. Install both macOS Rust targets and the locked npm dependencies, then build the DMG.

   ```sh
   rustup target add aarch64-apple-darwin x86_64-apple-darwin
   npm ci
   bash scripts/build-dmg.sh
   ```

   The script builds the frontend and app, signs the bundle ad hoc and verifies the disk image, signature, architectures and version. The resulting DMG works on both Apple silicon and Intel Macs.

### Install and open TubeSelect

1. Open the locally built DMG for the current project version.

   ```sh
   version=$(node -p 'require("./tauri.conf.json").version')
   open "target/universal-apple-darwin/release/bundle/dmg/TubeSelect_${version}_universal.dmg"
   ```

2. Quit TubeSelect if it is running. Drag **TubeSelect** into **Applications** and choose **Replace** if you are updating an existing installation. Eject the disk image.
3. Open **TubeSelect** from **Applications**. If macOS blocks the first launch because it cannot verify the developer, follow [Apple’s instructions](https://support.apple.com/en-us/102445) for opening an app you trust.
4. Choose **Create new** and enter a path such as `~/Documents/tubeselect.sqlite3`, or choose **Open existing** and enter your existing SQLite database path. In **Channels**, add a channel using its `UC…` ID or `/channel/…` link, then click **Refresh**.

### Run sync from Terminal or cron

After setting up the database, run this command to refresh feeds and download pending videos at up to 360p without opening the window.

```sh
/Applications/TubeSelect.app/Contents/MacOS/tubeselect sync
```

To run sync daily at 8 PM, add this line with `crontab -e`.

```cron
0 20 * * * PATH=/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin /Applications/TubeSelect.app/Contents/MacOS/tubeselect sync >> "$HOME/tubeselect-sync.log" 2>&1
```

## Install the executable with Cargo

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

If you installed with Cargo, use this line instead in `crontab -e` to run daily at 8 PM.

```cron
0 20 * * * PATH=/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin "$HOME/.cargo/bin/tubeselect" sync >> "$HOME/tubeselect-sync.log" 2>&1
```

## Releases

For a new release, update the version in Cargo.toml and tauri.conf.json, run `npm version X.Y.Z --no-git-tag-version` with the same version and refresh Cargo.lock with `cargo check`. Commit the changes and merge into main. GitHub Actions publishes the universal DMG once per version with notes from Conventional Commits.
