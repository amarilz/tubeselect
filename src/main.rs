use std::io::{self, IsTerminal};
mod config;
mod download;
mod feed;
mod store;
use anyhow::{Context, Result};
use std::sync::Mutex;
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread,
};
use store::{Channel, Store, Video};
enum JobUpdate {
    Progress(String),
    Finished(Result<String>),
}

struct DownloadRequest {
    video: Video,
    quality: u16,
}

struct App {
    db: PathBuf,
    downloads: PathBuf,
    store: Store,
    channels: Vec<Channel>,
    videos: Vec<Video>,
    manual_videos: Vec<Video>,
    status: String,
    job: Option<Receiver<JobUpdate>>,
    active_download: Option<String>,
    download_queue: VecDeque<DownloadRequest>,
    download_errors: HashMap<String, String>,
}

impl App {
    fn new(db: PathBuf, store: Store, downloads: PathBuf) -> Result<Self> {
        let mut app = Self {
            db,
            downloads,
            store,
            channels: Vec::new(),
            videos: Vec::new(),
            manual_videos: Vec::new(),
            status: String::new(),
            job: None,
            active_download: None,
            download_queue: VecDeque::new(),
            download_errors: HashMap::new(),
        };
        app.reload()?;
        Ok(app)
    }

    fn reload(&mut self) -> Result<()> {
        let mut next_videos = self.store.pending_videos()?;
        for video in &self.manual_videos {
            if !next_videos.iter().any(|pending| pending.id == video.id) {
                next_videos.push(video.clone());
            }
        }
        self.channels = self.store.channels()?;
        self.videos = next_videos;
        Ok(())
    }
    fn start(
        &mut self,
        status: &str,
        work: impl FnOnce(Store, &Sender<JobUpdate>) -> Result<String> + Send + 'static,
    ) {
        let db = self.db.clone();
        let (sender, receiver) = mpsc::channel();
        self.job = Some(receiver);
        self.status = status.into();
        thread::spawn(move || {
            let result = Store::open(&db).and_then(|store| work(store, &sender));
            let _ = sender.send(JobUpdate::Finished(result));
        });
    }

    fn poll_job(&mut self) -> Result<()> {
        let Some(job) = &self.job else { return Ok(()) };
        let result = loop {
            match job.try_recv() {
                Ok(JobUpdate::Progress(status)) => self.status = status,
                Ok(JobUpdate::Finished(result)) => break result,
                Err(TryRecvError::Empty) => return Ok(()),
                Err(TryRecvError::Disconnected) => {
                    break Err(anyhow::anyhow!("Operation interrupted"));
                }
            }
        };
        self.job = None;
        let video_id = self.active_download.take();
        self.status = match result {
            Ok(status) => {
                if let Some(id) = video_id {
                    self.manual_videos.retain(|video| video.id != id);
                }
                status
            }
            Err(error) => {
                let mut message = format!("{error:#}");
                message.retain(|ch| !ch.is_control());
                if let Some(id) = video_id {
                    self.download_errors.insert(id, message.clone());
                }
                message
            }
        };
        self.status.retain(|ch| !ch.is_control());
        self.reload()?;
        self.start_next_download();
        Ok(())
    }

    fn download_position(&self, id: &str) -> Option<usize> {
        if self.active_download.as_deref() == Some(id) {
            return Some(0);
        }
        self.download_queue
            .iter()
            .position(|request| request.video.id == id)
            .map(|position| position + 1)
    }

    fn enqueue_download(&mut self, video: Video, quality: u16) {
        if self.download_position(&video.id).is_some() {
            return;
        }
        self.download_queue
            .push_back(DownloadRequest { video, quality });
        self.start_next_download();
    }

    fn start_next_download(&mut self) {
        if self.job.is_some() {
            return;
        }
        if let Some(request) = self.download_queue.pop_front() {
            let DownloadRequest { video, quality } = request;
            self.download_errors.remove(&video.id);
            self.active_download = Some(video.id.clone());
            let directory = self.downloads.clone();
            let standalone = self
                .manual_videos
                .iter()
                .any(|manual| manual.id == video.id);
            self.start(
                "Checking available formats on YouTube…",
                move |store, updates| {
                    download::download(
                        (!standalone).then_some(&store),
                        &directory,
                        &video,
                        quality,
                        |status| {
                            let _ = updates.send(JobUpdate::Progress(status));
                        },
                    )
                },
            );
        }
    }

    fn refresh(&mut self) {
        self.start("Checking feeds…", |mut store, _| {
            let (summary, failures) = refresh_feeds(&mut store)?;
            if failures.is_empty() {
                Ok(summary)
            } else {
                Ok(format!("{summary} · Errors: {}", failures.join(", ")))
            }
        });
    }
}
fn absolute_input_path(input: &str) -> Result<PathBuf> {
    let input = input
        .strip_prefix('"')
        .and_then(|path| path.strip_suffix('"'))
        .or_else(|| {
            input
                .strip_prefix('\'')
                .and_then(|path| path.strip_suffix('\''))
        })
        .unwrap_or(input);
    let path = match input.strip_prefix("~/") {
        Some(relative) => dirs::home_dir()
            .context("Home directory unavailable")?
            .join(relative),
        None => Path::new(input).to_owned(),
    };
    Ok(std::path::absolute(path)?)
}

fn refresh_feeds(store: &mut Store) -> Result<(String, Vec<String>)> {
    let mut added = 0;
    let mut failures = Vec::new();
    for channel in store.channels()? {
        match feed::fetch(&channel.id).and_then(|feed| store.save_feed(&channel.id, feed)) {
            Ok(count) => added += count,
            Err(error) => failures.push(format!("{} ({error:#})", channel.name)),
        }
    }
    let summary = if added == 1 {
        "1 nuovo video".into()
    } else {
        format!("{added} new videos")
    };
    Ok((summary, failures))
}

fn saved_database_path(config_file: &Path) -> Result<Option<(PathBuf, bool)>> {
    match config::load(config_file)? {
        Some(path) => Ok(Some((path, false))),
        None => Ok(config::load(&config::legacy_path_file()?)?.map(|path| (path, true))),
    }
}

fn open_configured_database() -> Result<Store> {
    let (path, _) = saved_database_path(&config::path_file()?)?
        .context("Database not configured. Run tubeselect --configure-db")?;
    Store::open(&path).with_context(|| format!("Could not open database {}", path.display()))
}

fn download_directory() -> Result<PathBuf> {
    let path = match config::load(&config::download_path_file()?)?
        .or_else(|| std::env::var_os("YOUTUBE_DOWNLOAD_DIR").map(PathBuf::from))
    {
        Some(path) => path,
        None => config::default_download_directory()?,
    };
    Ok(std::path::absolute(path)?)
}

fn download_pending(store: &Store) -> Result<usize> {
    let videos = store.pending_videos()?;
    if videos.is_empty() {
        println!("No pending videos.");
        return Ok(0);
    }

    let directory = download_directory()?;
    config::validate_download_directory(&directory)?;
    let quality = download::QUALITIES[0];
    let show_progress = io::stdout().is_terminal();
    let mut failures = 0;
    for (index, video) in videos.iter().enumerate() {
        println!(
            "[{}/{}] {} · {}",
            index + 1,
            videos.len(),
            video.channel,
            video.title
        );
        match download::download(Some(store), &directory, video, quality, |status| {
            if show_progress {
                println!("  {status}");
            }
        }) {
            Ok(status) => println!("{status}"),
            Err(error) => {
                failures += 1;
                eprintln!("{} · {}: {error:#}", video.channel, video.title);
            }
        }
    }
    println!(
        "Scaricati: {} su {}.",
        videos.len() - failures,
        videos.len()
    );
    Ok(failures)
}

fn run_sync() -> Result<()> {
    let mut store = open_configured_database()?;
    let (summary, failures) = refresh_feeds(&mut store)?;
    println!("{summary}");
    for failure in &failures {
        eprintln!("{failure}");
    }
    let download_failures = download_pending(&store)?;
    anyhow::ensure!(
        failures.is_empty() && download_failures == 0,
        "Failed feed updates: {}. Failed downloads: {download_failures}.",
        failures.len()
    );
    Ok(())
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1).peekable();
    if args.next_if(|arg| arg == "sync").is_some() {
        return match (args.next().as_deref(), args.next()) {
            (None, None) => run_sync(),
            (Some("--help" | "-h"), None) => {
                println!(
                    "Usage: tubeselect sync\nUpdate feeds and download pending videos as MP4 at up to 360p without opening the desktop app."
                );
                Ok(())
            }
            _ => anyhow::bail!("Usage: tubeselect sync"),
        };
    }
    let mut configure = false;
    for arg in args {
        match arg.as_str() {
            "--configure-db" => configure = true,
            "--help" | "-h" => {
                println!(
                    "tubeselect · YouTube channels, feeds and downloads\n\nUsage: tubeselect [--configure-db]\n     tubeselect sync\nTubeSelect remembers your database. Use --configure-db to change it.\nOpen Settings to choose where to save videos. The default is your Downloads folder."
                );
                return Ok(());
            }
            _ => anyhow::bail!("Unknown option: {arg}"),
        }
    }

    let initial = if configure {
        None
    } else {
        saved_database_path(&config::path_file()?)
            .ok()
            .flatten()
            .and_then(|(path, _)| {
                let store = Store::open(&path).ok()?;
                App::new(path, store, download_directory().ok()?).ok()
            })
    };
    tauri::Builder::default()
        .manage(Mutex::new(initial))
        .invoke_handler(tauri::generate_handler![desktop])
        .run(tauri::generate_context!())?;
    Ok(())
}

#[tauri::command]
fn desktop(
    state: tauri::State<'_, Mutex<Option<App>>>,
    action: String,
    input: String,
    quality: u16,
    shorts: bool,
) -> Result<serde_json::Value, String> {
    let mut session = state.lock().map_err(|_| "Session interrupted")?;
    let mut update = || -> Result<_> {
        if matches!(action.as_str(), "open" | "create") {
            let path = absolute_input_path(input.trim())?;
            let store = if action == "create" {
                Store::create(&path)?
            } else {
                Store::open(&path)?
            };
            let app = App::new(path, store, download_directory()?)?;
            config::save(&config::path_file()?, &app.db)?;
            *session = Some(app);
        }
        let Some(app) = session.as_mut() else {
            return Ok(serde_json::Value::Null);
        };
        app.poll_job()?;
        match action.as_str() {
            "open" | "create" | "poll" => {}
            "refresh" | "add" if app.job.is_some() => anyhow::bail!("Operation in progress"),
            "refresh" => app.refresh(),
            "add" => {
                let id = feed::channel_id(&input)?;
                app.start("Reading channel…", move |store, _| {
                    let feed = feed::fetch(&id)?;
                    store.add(&id, &feed.name, shorts)?;
                    Ok(format!("Channel saved · {}", feed.name))
                });
            }
            "remove" => {
                app.store.remove(&input)?;
                app.reload()?;
            }
            "discard" => discard_video(app, &input)?,
            "directory" => {
                let path = if input.trim().is_empty() {
                    config::default_download_directory()?
                } else {
                    absolute_input_path(input.trim())?
                };
                config::validate_download_directory(&path)?;
                config::save(&config::download_path_file()?, &path)?;
                app.downloads = path;
            }
            "link" | "download" => {
                anyhow::ensure!(matches!(quality, 360 | 480 | 720), "Invalid quality");
                let id = if action == "link" {
                    feed::video_id(&input)?
                } else {
                    input.clone()
                };
                let video = if let Some(video) = app.videos.iter().find(|v| v.id == id) {
                    video.clone()
                } else {
                    anyhow::ensure!(action == "link", "Video unavailable");
                    let video = Video {
                        title: format!("https://youtu.be/{id}"),
                        channel: "Direct link".into(),
                        id,
                    };
                    app.manual_videos.push(video.clone());
                    app.reload()?;
                    video
                };
                app.enqueue_download(video, quality);
            }
            _ => anyhow::bail!("Unknown command"),
        }
        let positions: HashMap<_, _> = app
            .videos
            .iter()
            .filter_map(|v| app.download_position(&v.id).map(|pos| (&v.id, pos)))
            .collect();
        Ok(
            serde_json::json!({"videos":app.videos,"channels":app.channels,"positions":positions,"errors":app.download_errors,"busy":app.job.is_some(),"status":app.status,"directory":app.downloads,"database":app.db}),
        )
    };
    update().map_err(|e| format!("{e:#}"))
}

fn discard_video(app: &mut App, id: &str) -> Result<()> {
    anyhow::ensure!(app.download_position(id).is_none(), "Video queued");
    if app.manual_videos.iter().any(|v| v.id == id) {
        app.manual_videos.retain(|v| v.id != id)
    } else {
        app.store.discard(id)?;
    }
    app.reload()
}
