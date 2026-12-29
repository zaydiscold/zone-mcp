//! `zone serve`: the daemon. It accepts paired phones over iroh, watches the backup folder,
//! and serves the local web page.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Result, anyhow, bail};
use iroh::{Endpoint, Watcher};
use serde_json::json;

use crate::audio::AudioStore;
use crate::background;
use crate::daemon_info::{self, DaemonInfo};
use crate::db::Db;
use crate::link::{self, LinkState};
use crate::watch::Watcher as BackupWatcher;
use crate::web::{self, WebState};
use crate::{events, info, paths, warn};

/// How often the daemon looks at which backup folder is set. Reading the folder itself
/// happens every half minute (see watch.rs).
const SETTING_POLL: Duration = Duration::from_secs(5);
/// How often the daemon refreshes what it says about itself in `daemon.json`.
const INFO_POLL: Duration = Duration::from_secs(5);
/// How long the relay must be gone before the log and the feed say so.
const RELAY_GRACE: Duration = Duration::from_secs(60);
/// The longest wait between two new endpoints while the relay stays gone ([`more_patience`]).
const RELAY_PATIENCE_MOST: Duration = Duration::from_secs(30 * 60);
/// How often a running zone looks at its own program file, to see whether an update replaced
/// it. `ZONE_SELF_CHECK_SECONDS` shortens it for tests.
const SELF_POLL: Duration = Duration::from_secs(10);
/// How often the daemon looks for a stop asked through `stop.request` (`zone stop`).
const STOP_POLL: Duration = Duration::from_secs(1);

pub struct Options {
    /// Port for the local web page. Falls back to a free port when taken.
    pub port: Option<u16>,
    /// Do not echo the log to stderr (the log file is still written).
    pub quiet: bool,
}

/// Set to `0` and this computer does not say it keeps meeting audio, so no phone sends any.
/// Recordings already here stay, and still follow their meetings when those are deleted.
pub const ENV_KEEP_AUDIO: &str = "ZONE_KEEP_AUDIO";

fn keeps_audio() -> bool {
    !matches!(std::env::var(ENV_KEEP_AUDIO).as_deref().map(str::trim), Ok("0") | Ok("off") | Ok("false") | Ok("no"))
}

/// Why `zone serve` stopped, which decides its exit status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// Ctrl-C in a terminal: the person stopped it on purpose.
    Interrupt,
    /// `zone stop`, `zone uninstall` or the tray's Quit, through `stop.request`: on purpose too.
    Requested,
    /// SIGTERM or SIGHUP. The service manager sends these when it stops zone itself
    /// (`launchctl bootout`, `kickstart -k`, logging out, `systemctl stop`), and then the exit
    /// status does not matter. Anything else that sends one (a stray `pkill -f "zone serve"`
    /// meant for a test copy) is not the person asking zone to stop, so zone exits the way a
    /// process ended by that signal reports it: 128 plus the signal. The login item's
    /// "restart unless it exited successfully" then brings zone back ten seconds later.
    // Only Unix delivers these; on Windows a console close ends the process without telling it.
    #[cfg_attr(not(unix), allow(dead_code))]
    Signal(i32),
    /// The program file was replaced by another version of zone (`zone update`, the install
    /// script, a package manager). The zone that is running ends and starts the one that is
    /// now on disk, in its place: same process, same arguments. Without this an update that
    /// nothing restarts (a `zone serve` in a terminal, a zone started by Zone for Mac) would
    /// leave the old version running until the next login.
    /// On Windows, where a running program cannot be replaced by another in the same process,
    /// zone ends with [`background::REPLACED_EXIT`] and its keeper starts the new version.
    Replaced,
}

impl Stop {
    pub fn exit_code(self) -> std::process::ExitCode {
        match self {
            Stop::Interrupt | Stop::Requested => std::process::ExitCode::SUCCESS,
            Stop::Signal(number) => std::process::ExitCode::from((128 + number).clamp(1, 255) as u8),
            // On Unix only reached when the new program could not be started: not a success, so
            // a login item starts zone again. On Windows the keeper starts the new program.
            Stop::Replaced => std::process::ExitCode::from(background::REPLACED_EXIT as u8),
        }
    }
}

/// A terminal or an older login item can start us with room for only 256 open files.
#[cfg(unix)]
fn raise_file_limit() -> std::io::Result<()> {
    let mut limit = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    // SAFETY: limit is writable and has the platform's rlimit layout.
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    let target = limit.rlim_max.min(4096);
    if limit.rlim_cur < target {
        limit.rlim_cur = target;
        // SAFETY: the initialized limit retains the hard limit returned above.
        if unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &limit) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Leave a stop intended for this process (or its keeper) in place.
fn clear_stale_stop(dir: &Path, since: f64) {
    let path = background::stop_request_path(dir);
    if path.exists() && !background::stop_requested_since(dir, since)
        && let Err(error) = std::fs::remove_file(&path)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        warn!("could not clear {}: {error}", path.display());
    }
}

pub async fn run(options: Options) -> Result<std::process::ExitCode> {
    // Where this program is, as it was started: asked now, before anything can replace it.
    let program = std::env::current_exe().ok();
    // A stop asked after this moment is for this zone (see background.rs).
    let stop_horizon = background::stop_horizon();
    let dir = paths::ensure_data_dir()?;
    let Some(lock) = daemon_info::acquire(&dir)? else {
        bail!("zone is already running for {} (see `zone status`).", dir.display());
    };
    let mut stops = StopSignals::listen();
    crate::log::init(&paths::log_file(&dir), !options.quiet);

    #[cfg(unix)]
    if let Err(error) = raise_file_limit() {
        warn!("could not raise the open file limit: {error}");
    }

    let db = Db::open_default()?;
    // Trim any WAL left over from earlier sessions before serving.
    db.checkpoint_truncate();
    let database_id = db.database_id()?;
    // Pairing codes that ran out while zone was not running.
    db.delete_expired_offers(paths::now_unix())?;
    let key = link::load_or_create_key(&dir, &db)?;
    let db = Arc::new(Mutex::new(db));
    // Meeting recordings phones sent. What may no longer be kept (a meeting deleted while
    // zone was not running, a file left half written) is cleared before anything is served.
    let audio = AudioStore::open(&dir)?;
    match audio.sweep(&db, paths::now_unix()) {
        Ok(swept) if swept.any() => info!("audio: cleared {} recordings that are no longer kept", swept.recordings + swept.partial + swept.stray),
        Ok(_) => {}
        Err(error) => warn!("audio: could not clear old recordings: {error:#}"),
    }

    let endpoint_id = link::endpoint_id_text(&key);
    let mut endpoint = link::bind(key.clone()).await?;
    let computer_name = paths::computer_name();

    let token = web::load_or_create_token(&dir)?;
    let preferred = options.port.or_else(env_port).unwrap_or(web::DEFAULT_PORT);
    let (listener, port) = web::bind(preferred).await?;

    // Only the lock owner clears the previous stop, just before announcing this start.
    clear_stale_stop(&dir, stop_horizon);
    let info = Arc::new(Mutex::new(DaemonInfo {
        pid: std::process::id(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        started_at: paths::now_unix(),
        updated_at: paths::now_unix(),
        endpoint_id: endpoint_id.clone(),
        http_port: port,
        relay_url: None,
        relay_connected: false,
        reachable_since: None,
        bound_sockets: endpoint.bound_sockets().iter().map(|s| s.to_string()).collect(),
        direct_addrs: Vec::new(),
        backup: Default::default(),
        stops_on_request: true,
    }));
    info.lock().map_err(|_| anyhow!("daemon state is unavailable"))?.write(&dir)?;
    let started = std::time::Instant::now();
    if let Ok(db) = db.lock() {
        events::record(&db, "daemon_started", json!({ "version": env!("CARGO_PKG_VERSION"), "pid": std::process::id(), "port": port }));
    }

    info!("zone {} started for {} (library {database_id})", env!("CARGO_PKG_VERSION"), dir.display());
    info!("link: endpoint id {endpoint_id}");
    info!("web: http://127.0.0.1:{port}/ (open it with `zone open`)");
    if port != preferred {
        warn!("web: port {preferred} was taken, using {port} instead");
    }

    let web_state = Arc::new(WebState {
        db: db.clone(),
        token,
        port,
        endpoint_id: endpoint_id.clone(),
        computer_name: computer_name.clone(),
        info: info.clone(),
        flash: crate::flash::worker::FlashWorker::start_keeping(db.clone(), keeps_audio().then(|| audio.clone())),
        audio: Some(audio.clone()),
        status_cache: Mutex::new(None),
    });
    let web_task = tokio::spawn(web::serve(listener, web_state));
    let state = LinkState::new(db.clone(), computer_name, keeps_audio().then(|| audio.clone()));
    let backup_task = tokio::spawn(watch_backup_folder(db.clone(), info.clone(), dir.clone()));
    // Words removed on the page are kept thirty days, then erased, whether or not the page is open.
    // A meeting's recording goes with its words, and one that stopped arriving is cleared.
    let erase_db = db.clone();
    let erase_audio = audio.clone();
    let erase_task = tokio::spawn(async move {
        loop {
            let (db, audio) = (erase_db.clone(), erase_audio.clone());
            let _ = tokio::task::spawn_blocking(move || {
                if let Ok(db) = db.lock() {
                    let _ = db.erase_old_removed(paths::now_unix());
                }
                if let Err(error) = audio.sweep(&db, paths::now_unix()) {
                    warn!("audio: could not clear old recordings: {error:#}");
                }
            })
            .await;
            tokio::time::sleep(Duration::from_secs(3600)).await;
        }
    });
    // When `zone install` asked for it: register with AI clients installed since. This only
    // adds zone where it never was; see clients.rs.
    tokio::task::spawn_blocking({
        let dir = dir.clone();
        move || {
            for line in crate::clients::register_on_start(&dir) {
                info!("mcp: {line}");
            }
        }
    });

    let stop = tokio::select! {
        never = supervise_link(&mut endpoint, key, state, info.clone(), dir.clone(), db.clone()) => match never {},
        stop = stops.wait() => stop,
        _ = program_replaced(program.clone()) => Stop::Replaced,
        _ = stop_requested(dir.clone(), stop_horizon) => Stop::Requested,
    };
    match stop {
        Stop::Interrupt => info!("zone is stopping"),
        Stop::Requested => info!("zone is stopping, as asked (zone stop)"),
        Stop::Signal(number) => info!("zone is stopping (signal {number})"),
        Stop::Replaced => info!("zone is stopping, to start the version that replaced it"),
    }
    for task in [web_task, backup_task, erase_task] {
        task.abort();
        // Until the task is gone its port is still held, and the next zone needs it.
        let _ = task.await;
    }
    // Lets open sessions finish their last frame and tells peers the endpoint is gone.
    let _ = tokio::time::timeout(Duration::from_secs(5), endpoint.close()).await;
    if let Ok(db) = db.lock() {
        events::record(&db, "daemon_stopped", json!({ "uptime_s": started.elapsed().as_secs_f64().round() }));
    }
    let _ = std::fs::remove_file(paths::daemon_info(&dir));
    drop(lock);
    #[cfg(unix)]
    if stop == Stop::Replaced
        && let Some(program) = program
    {
        use std::os::unix::process::CommandExt;
        // Returns only when the new program could not be started.
        let error = std::process::Command::new(&program).args(std::env::args_os().skip(1)).exec();
        warn!("could not start {}: {error}", program.display());
    }
    Ok(stop.exit_code())
}

/// What `program --version` says its version is.
fn version_of(program: &Path) -> Option<String> {
    let output = background::hide(&mut std::process::Command::new(program)).arg("--version").stdin(std::process::Stdio::null()).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    Some(text.trim().strip_prefix("zone ")?.trim().to_string()).filter(|version| !version.is_empty())
}

/// Returns once the program file has been replaced by another version of zone that runs.
/// The same version put there again (a reinstall, a rebuild) changes nothing.
///
/// On Windows only a zone started by its keeper looks: the keeper starts the new version once
/// this one has ended. A `zone serve` in a terminal carries on, and `zone status` says that it
/// is the older version.
async fn program_replaced(program: Option<PathBuf>) {
    #[cfg(windows)]
    let program = program.filter(|_| std::env::var_os(background::ENV_SUPERVISED).is_some());
    let Some(program) = program else { return std::future::pending().await };
    let poll = std::env::var("ZONE_SELF_CHECK_SECONDS").ok().and_then(|v| v.trim().parse::<f64>().ok()).filter(|s| *s > 0.0).map(Duration::from_secs_f64).unwrap_or(SELF_POLL);
    let look = |path: &Path| std::fs::metadata(path).ok().map(|m| file_identity(&m));
    let Some(mut seen) = look(&program) else { return std::future::pending().await };
    loop {
        tokio::time::sleep(poll).await;
        // Gone for a moment (an installer that removes before it moves) is not replaced yet.
        let Some(now) = look(&program) else { continue };
        if now == seen {
            continue;
        }
        // Look twice, so a file still being written is not started half made.
        tokio::time::sleep(poll.min(Duration::from_secs(2))).await;
        if look(&program) != Some(now) {
            continue;
        }
        seen = now;
        let asked = tokio::task::spawn_blocking({
            let program = program.clone();
            move || version_of(&program)
        })
        .await;
        match asked {
            Ok(Some(version)) if version != env!("CARGO_PKG_VERSION") => {
                info!("zone {version} replaced this zone {} at {}", env!("CARGO_PKG_VERSION"), program.display());
                return;
            }
            Ok(Some(_)) => {}
            _ => warn!("the program at {} changed and does not run as zone. This zone {} keeps running.", program.display(), env!("CARGO_PKG_VERSION")),
        }
    }
}

/// What tells one program file from another at the same path.
#[cfg(unix)]
fn file_identity(metadata: &std::fs::Metadata) -> (u64, u64, u64, i64, i64) {
    use std::os::unix::fs::MetadataExt;
    (metadata.dev(), metadata.ino(), metadata.size(), metadata.mtime(), metadata.mtime_nsec())
}

/// What tells one program file from another at the same path. An update on Windows moves the
/// running program aside and puts a new file in its place, which was created at another time.
#[cfg(windows)]
fn file_identity(metadata: &std::fs::Metadata) -> (u64, u64, u64) {
    use std::os::windows::fs::MetadataExt;
    (metadata.file_size(), metadata.creation_time(), metadata.last_write_time())
}

/// Returns when `zone stop` (or anything else through `stop.request`) asks this zone to stop.
async fn stop_requested(dir: PathBuf, since: f64) {
    loop {
        tokio::time::sleep(STOP_POLL).await;
        if background::stop_requested_since(&dir, since) {
            return;
        }
    }
}

fn env_port() -> Option<u16> {
    std::env::var("ZONE_PORT").ok()?.trim().parse().ok()
}

/// The signals that stop zone, listened for from before zone says it is running: a signal
/// that arrives in zone's first moments is then a stop like any other (clean up, and the exit
/// status that says which signal), not the end of a program that was not listening yet.
struct StopSignals {
    #[cfg(unix)]
    interrupt: Option<tokio::signal::unix::Signal>,
    #[cfg(unix)]
    terminate: Option<tokio::signal::unix::Signal>,
    #[cfg(unix)]
    hangup: Option<tokio::signal::unix::Signal>,
}

impl StopSignals {
    fn listen() -> StopSignals {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            StopSignals { interrupt: signal(SignalKind::interrupt()).ok(), terminate: signal(SignalKind::terminate()).ok(), hangup: signal(SignalKind::hangup()).ok() }
        }
        #[cfg(not(unix))]
        StopSignals {}
    }

    async fn wait(&mut self) -> Stop {
        #[cfg(unix)]
        {
            async fn got(signal: &mut Option<tokio::signal::unix::Signal>) {
                match signal.as_mut() {
                    Some(signal) => {
                        signal.recv().await;
                    }
                    None => std::future::pending().await,
                }
            }
            tokio::select! {
                _ = got(&mut self.interrupt) => Stop::Interrupt,
                _ = got(&mut self.terminate) => Stop::Signal(libc::SIGTERM),
                _ = got(&mut self.hangup) => Stop::Signal(libc::SIGHUP),
            }
        }
        #[cfg(not(unix))]
        {
            let _ = tokio::signal::ctrl_c().await;
            Stop::Interrupt
        }
    }
}

/// The stop select drops this future and its JoinSet, leaving the current endpoint
/// with the caller for graceful shutdown, even if a retry was in progress.
async fn supervise_link(
    endpoint: &mut Endpoint,
    key: iroh::SecretKey,
    state: Arc<LinkState>,
    info: Arc<Mutex<DaemonInfo>>,
    dir: PathBuf,
    db: Arc<Mutex<Db>>,
) -> std::convert::Infallible {
    let mut delay = Duration::from_secs(1);
    let mut relay_lost = false;
    let mut patience = RELAY_GRACE;
    loop {
        let started = Instant::now();
        let mut tasks = tokio::task::JoinSet::new();
        let (listener, sessions) = (endpoint.clone(), state.clone());
        tasks.spawn(async move {
            link::accept_loop(listener, sessions).await;
            "accept_loop_stopped"
        });
        let relay_seen = Arc::new(AtomicBool::new(false));
        tasks.spawn(keep_info_fresh(endpoint.clone(), info.clone(), dir.clone(), db.clone(), Relay {
            lost: relay_lost,
            patience,
            seen: relay_seen.clone(),
            state: state.clone(),
        }));
        let reason = match tasks.join_next().await {
            Some(Ok(reason)) => reason,
            Some(Err(error)) => {
                warn!("link: transport task failed: {error}");
                "transport_task_failed"
            }
            None => unreachable!(),
        };
        relay_lost = reason == "relay_lost";
        patience = match (relay_seen.load(Ordering::Relaxed), relay_lost) {
            (true, _) => RELAY_GRACE,
            (false, true) => more_patience(patience),
            (false, false) => patience,
        };
        tasks.shutdown().await;
        warn!("link: restarting endpoint ({reason})");
        if let Ok(mut current) = info.lock() {
            current.relay_connected = false;
            current.reachable_since = None;
            current.relay_url = None;
            current.direct_addrs.clear();
            current.bound_sockets.clear();
            current.updated_at = paths::now_unix();
            let _ = current.write(&dir);
        }
        let _ = tokio::time::timeout(Duration::from_secs(5), endpoint.close()).await;
        if started.elapsed() >= RELAY_GRACE * 2 {
            delay = Duration::from_secs(1);
        }
        loop {
            tokio::time::sleep(delay).await;
            delay = (delay * 2).min(Duration::from_secs(30));
            match link::bind(key.clone()).await {
                Ok(next) => {
                    *endpoint = next;
                    break;
                }
                Err(error) => warn!("link: could not restart endpoint: {error:#}. Retrying in {} seconds.", delay.as_secs()),
            }
        }
        info!("link: rebound endpoint after {reason}");
        let db = db.clone();
        tokio::task::spawn_blocking(move || {
            if let Ok(db) = db.lock() {
                events::record(&db, "link_rebound", json!({ "reason": reason }));
            }
        });
    }
}

/// Whether this computer slept through a pause that was meant to last `meant`. Told by the wall
/// clock alone: the monotonic clock stops during sleep on a Mac and on Linux and runs on in
/// Windows, so comparing the two never noticed a Windows laptop waking up. A computer too busy to
/// come back for that long looks the same, and looking at its network once more does no harm.
fn woke(wall: Duration, meant: Duration) -> bool {
    wall.saturating_sub(meant) > Duration::from_secs(15)
}

/// How long to wait for the relay before the next new endpoint, when the last one never reached
/// it either. A new endpoint has a new port, so where the relay cannot be reached at all (a
/// company network, a router with no internet) starting one every minute would keep moving the
/// computer away from phones that reach it directly.
fn more_patience(patience: Duration) -> Duration {
    (patience * 5).min(RELAY_PATIENCE_MOST)
}

/// What [`keep_info_fresh`] needs to decide that the endpoint should be replaced.
struct Relay {
    /// The loss was already said, by the endpoint before this one.
    lost: bool,
    /// How long the relay may be gone.
    patience: Duration,
    /// Set once this endpoint has reached the relay.
    seen: Arc<AtomicBool>,
    /// A phone that is syncing directly is never cut off for the relay's sake.
    state: Arc<LinkState>,
}

/// Keeps `daemon.json` describing how this computer can be reached right now.
async fn keep_info_fresh(endpoint: Endpoint, info: Arc<Mutex<DaemonInfo>>, dir: PathBuf, db: Arc<Mutex<Db>>, relay: Relay) -> &'static str {
    // What the log and the feed last said: None before anything was said, then connected or not.
    let mut said = relay.lost.then_some(false);
    let mut previous = SystemTime::now();
    let mut pause = Duration::ZERO;
    let mut lost_since: Option<std::time::Instant> = None;
    let mut polls = 0u32;
    loop {
        let now = SystemTime::now();
        if woke(now.duration_since(previous).unwrap_or_default(), pause) {
            info!("link: this computer was asleep, looking at its network again");
            lost_since = None;
            if tokio::time::timeout(INFO_POLL, endpoint.network_change()).await.is_err() && !relay.state.in_session() {
                return "wake_refresh_timeout";
            }
        }
        previous = now;
        let addr = endpoint.addr();
        let relay_url = addr.relay_urls().next().map(|url| url.to_string());
        let relay_connected = endpoint.home_relay_status().get().iter().any(|status| status.is_connected());
        if relay_connected {
            relay.seen.store(true, Ordering::Relaxed);
        }
        let direct_addrs: Vec<String> = addr.ip_addrs().map(|a| a.to_string()).collect();
        let bound: Vec<String> = endpoint.bound_sockets().iter().map(|s| s.to_string()).collect();
        // The relay connection blinks: on a laptop going in and out of sleep it dropped and came
        // back every minute or so, and each blink was two lines in the log and two events in a
        // feed that keeps 2000, so a few nights of it pushed out every sync worth reading. A loss
        // is said once it has lasted RELAY_GRACE, and a return only after a loss was said.
        // daemon.json below still says the truth every poll.
        lost_since = if relay_connected { None } else { lost_since.or_else(|| Some(std::time::Instant::now())) };
        let say = match (relay_connected, said) {
            (true, Some(true)) => None,
            (true, _) => relay_url.as_ref().map(|_| true),
            (false, Some(false)) => None,
            (false, _) => lost_since.filter(|since| since.elapsed() >= RELAY_GRACE).map(|_| false),
        };
        if let Some(connected) = say {
            match connected {
                true => info!("link: reachable through the relay {}", relay_url.as_deref().unwrap_or_default()),
                false => warn!("link: no relay connection. Phones on other networks cannot reach this computer until it returns."),
            }
            // In the feed too. Off the async threads: the library may be busy with an import.
            let (db, url) = (db.clone(), relay_url.clone());
            let _ = tokio::task::spawn_blocking(move || {
                if let Ok(db) = db.lock() {
                    match connected {
                        true => events::record(&db, "relay_connected", json!({ "relay_url": url })),
                        false => events::record(&db, "relay_lost", json!({})),
                    }
                }
            })
            .await;
            said = Some(connected);
        }
        if let Ok(mut current) = info.lock() {
            let changed = current.relay_url != relay_url
                || current.relay_connected != relay_connected
                || current.direct_addrs != direct_addrs
                || current.bound_sockets != bound;
            current.relay_url = relay_url;
            current.relay_connected = relay_connected;
            current.reachable_since = current.reachable_since.or_else(|| Some(paths::now_unix())).filter(|_| relay_connected);
            current.direct_addrs = direct_addrs;
            current.bound_sockets = bound;
            // Rewritten at least once a minute so `zone doctor` can tell it is alive.
            if changed || paths::now_unix() - current.updated_at > 60.0 {
                current.updated_at = paths::now_unix();
                let _ = current.write(&dir);
            }
        }
        if lost_since.is_some_and(|since| since.elapsed() >= relay.patience) && !relay.state.in_session() {
            return "relay_lost";
        }
        // Look often while the relay connection is still coming up, then settle down. A pairing
        // code waits for it, with a person watching.
        let young = polls < 60;
        polls += 1;
        pause = match (young, relay_connected) {
            (true, false) => Duration::from_millis(250),
            (true, true) => Duration::from_secs(1),
            (false, _) => INFO_POLL,
        };
        tokio::time::sleep(pause).await;
    }
}

/// Re-imports the backup folder whenever a `library.json` in it changes. See watch.rs for
/// why none of this ever waits for the folder.
async fn watch_backup_folder(db: Arc<Mutex<Db>>, info: Arc<Mutex<DaemonInfo>>, dir: PathBuf) {
    let watcher = Arc::new(Mutex::new(BackupWatcher::new(db, info, dir)));
    // Never slower than the folder poll itself, when that was shortened.
    let setting_poll = SETTING_POLL.min(Duration::from_secs_f64(watcher.lock().map(|w| w.poll_seconds()).unwrap_or(30.0)));
    loop {
        let stepped = tokio::task::spawn_blocking({
            let watcher = watcher.clone();
            move || {
                let Ok(mut watcher) = watcher.lock() else { return false };
                if let Err(error) = watcher.tick(paths::now_unix()) {
                    warn!("backup folder: {error:#}");
                }
                watcher.reading()
            }
        })
        .await;
        // While a read is in flight, look for its answer every second. Otherwise the setting
        // is checked every few seconds, and the folder itself every half minute.
        let reading = stepped.unwrap_or(false);
        tokio::time::sleep(if reading { Duration::from_secs(1) } else { setting_poll }).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_restart_clears_only_an_old_stop_request() {
        let dir = tempfile::tempdir().unwrap();
        let path = background::stop_request_path(dir.path());
        std::fs::write(&path, "10.5\n").unwrap();
        clear_stale_stop(dir.path(), 10.5);
        assert!(path.exists());
        clear_stale_stop(dir.path(), 11.0);
        assert!(!path.exists());
    }

    #[test]
    fn a_pause_that_took_far_longer_than_meant_was_sleep() {
        assert!(!woke(Duration::from_secs(20), INFO_POLL));
        assert!(woke(Duration::from_secs(21), INFO_POLL));
        assert!(!woke(Duration::ZERO, INFO_POLL), "the clock was set back");
    }

    #[test]
    fn a_relay_that_never_answers_is_asked_less_and_less_often() {
        let waits: Vec<u64> = std::iter::successors(Some(RELAY_GRACE), |p| Some(more_patience(*p))).take(5).map(|p| p.as_secs()).collect();
        assert_eq!(waits, [60, 300, 1500, 1800, 1800]);
    }

    #[tokio::test]
    async fn closed_listener_rebinds_with_the_same_identity() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Db::open_in_memory().unwrap()));
        let state = LinkState::new(db.clone(), "test".into(), None);
        let key = iroh::SecretKey::from_bytes(&paths::random_bytes());
        let mut endpoint = link::bind(key.clone()).await.unwrap();
        let id = endpoint.id();
        let original = endpoint.clone();
        let info = Arc::new(Mutex::new(DaemonInfo::default()));
        tokio::select! {
            never = supervise_link(&mut endpoint, key, state, info.clone(), dir.path().into(), db.clone()) => match never {},
            _ = async {
                original.close().await;
                loop {
                    let rebound = db.lock().unwrap().events(None, None, 10).unwrap().iter().any(|e| e.event == "link_rebound");
                    if rebound && !info.lock().unwrap().bound_sockets.is_empty() {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
            } => {}
            _ = tokio::time::sleep(Duration::from_secs(15)) => panic!("listener was not replaced"),
        }
        assert_eq!(endpoint.id(), id);
        endpoint.close().await;
    }
}
