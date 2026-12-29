//! Carrier 1: Link. The computer's side of the iroh conversation in PROTOCOL.md.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use iroh::endpoint::{Connection, Incoming, RecvStream, SendStream, presets};
use iroh::{Endpoint, RelayMode, RelayUrl, SecretKey};
use serde_json::{Value, json};
use tokio::sync::{Semaphore, watch};

use crate::audio::{self, AudioStore, Ready, Stored};
use crate::codec::{self, FrameError, IDLE_TIMEOUT};
use crate::db::{self, Admission, Applied, Db, Delivery, PhoneInfo};
use crate::item::{Carrier, Item};
use crate::{events, paths};
use crate::{info, warn};

/// The protocol name both endpoints must offer.
pub const ALPN: &[u8] = b"zone-sync/1";
pub const PROTOCOL_VERSION: i64 = 1;

/// Sessions served at once. A phone normally holds one. While it reconnects, the session
/// it replaces and the new one both count until the old one ends, so three phones can
/// hand over together and still have room. More than this is refused as `busy`.
const MAX_SESSIONS: usize = 8;
/// How long a phone waits for a place before it is told the computer is busy.
const PLACE_PATIENCE: Duration = Duration::from_millis(1500);
/// While a phone keeps sending, the feed says so this often (`link_receiving`).
const RECEIVING_EVERY: Duration = Duration::from_secs(4);
/// Frames further apart than this are separate sends, not one long one.
const RECEIVING_GAP: Duration = Duration::from_secs(10);

/// Use a relay other than iroh's defaults: `ZONE_RELAY_URL=https://relay.example.com`.
pub const ENV_RELAY_URL: &str = "ZONE_RELAY_URL";

/// One open session from a phone. A newer session from the same phone replaces it.
struct LiveSession {
    generation: u64,
    cancel: watch::Sender<bool>,
}

/// The session this task owns, and the signal that a newer one has taken its place.
struct Claim {
    generation: u64,
    cancel: watch::Receiver<bool>,
}

/// Which phone currently holds a session. Releasing an older generation does nothing,
/// so a session that was replaced cannot clear the one that replaced it.
struct Sessions {
    live: Mutex<HashMap<String, LiveSession>>,
    next: AtomicU64,
}

impl Sessions {
    fn new() -> Self {
        Self { live: Mutex::new(HashMap::new()), next: AtomicU64::new(0) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, LiveSession>> {
        self.live.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Ends whatever session this phone already has, and owns the slot from now on.
    fn claim(&self, endpoint_id: &str) -> Claim {
        let generation = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let (sender, cancel) = watch::channel(false);
        if let Some(old) = self.lock().insert(endpoint_id.to_string(), LiveSession { generation, cancel: sender }) {
            let _ = old.cancel.send(true);
        }
        Claim { generation, cancel }
    }

    fn release(&self, endpoint_id: &str, generation: u64) {
        let mut live = self.lock();
        if live.get(endpoint_id).is_some_and(|session| session.generation == generation) {
            live.remove(endpoint_id);
        }
    }
}

/// Shared by every session.
pub struct LinkState {
    pub db: Arc<Mutex<Db>>,
    /// What this computer calls itself, for when no name was chosen (`zone name`).
    pub computer_name: String,
    /// Where meeting recordings are kept. Without it the welcome does not say this computer
    /// keeps audio, and no phone sends any.
    pub audio: Option<Arc<AudioStore>>,
    sessions: Semaphore,
    live: Sessions,
}

impl LinkState {
    pub fn new(db: Arc<Mutex<Db>>, computer_name: String, audio: Option<Arc<AudioStore>>) -> Arc<Self> {
        Arc::new(Self { db, computer_name, audio, sessions: Semaphore::new(MAX_SESSIONS), live: Sessions::new() })
    }

    /// Whether some phone is in a session right now.
    pub fn in_session(&self) -> bool {
        !self.live.lock().is_empty()
    }
}

/// Drops this task's claim when the session ends, however it ends.
struct ClaimGuard {
    state: Arc<LinkState>,
    endpoint_id: String,
    generation: u64,
}

impl Drop for ClaimGuard {
    fn drop(&mut self) {
        self.state.live.release(&self.endpoint_id, self.generation);
    }
}

/// Loads this computer's iroh secret key, creating it the first time. The file holds the 32
/// key bytes as hex and is readable only by its owner.
pub fn load_or_create_key(dir: &Path, db: &Db) -> Result<SecretKey> {
    let expected = db.meta_get("endpoint_id")?;
    let key = match read_key(dir)? {
        Some(key) => key,
        None if expected.is_some() || db.has_paired_phones()? => {
            bail!("endpoint.key is missing for an existing Zone library with a recorded identity or paired phones. Restore the original endpoint.key beside zone.db in {} from backup. To reset identity, stop Zone, move the entire data folder aside, restart with a new library and pair each phone again.", dir.display());
        }
        None => {
            let key = SecretKey::from_bytes(&paths::random_bytes::<32>());
            paths::write_private(&paths::secret_key(dir), format!("{}\n", paths::hex(&key.to_bytes())).as_bytes())?;
            key
        }
    };
    let id = endpoint_id_text(&key);
    match expected {
        Some(expected) if expected != id => bail!("endpoint.key does not match zone.db in {}. Restore the original endpoint.key from the same backup as the library.", dir.display()),
        None => db.meta_set("endpoint_id", &id)?,
        _ => {}
    }
    let path = paths::secret_key(dir);
    if paths::is_shared_with_others(&path) {
        paths::write_private(&path, format!("{}\n", paths::hex(&key.to_bytes())).as_bytes())?;
    }
    Ok(key)
}

/// The stored key, if there is one. Never creates it.
pub fn read_key(dir: &Path) -> Result<Option<SecretKey>> {
    let path = paths::secret_key(dir);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
    };
    let bytes = paths::unhex(text.trim()).filter(|b| b.len() == 32).with_context(|| {
        format!("{} is damaged. Restore the original endpoint.key from a backup of this library.", path.display())
    })?;
    let bytes: [u8; 32] = bytes.try_into().expect("length checked");
    Ok(Some(SecretKey::from_bytes(&bytes)))
}

/// This computer's endpoint id in iroh's standard text form (64 lowercase hex characters).
pub fn endpoint_id_text(key: &SecretKey) -> String {
    key.public().to_string()
}

/// A custom relay from the environment, when one is set.
/// Set to 1 to use only the relay, never a direct path.
const ENV_RELAY_ONLY: &str = "ZONE_LINK_RELAY_ONLY";

pub fn custom_relay() -> Result<Option<RelayUrl>> {
    match std::env::var(ENV_RELAY_URL) {
        Ok(url) if !url.trim().is_empty() => {
            let relay = RelayUrl::from_str(url.trim()).map_err(|e| anyhow!("{ENV_RELAY_URL} is not a valid URL: {e}"))?;
            Ok(Some(relay))
        }
        _ => Ok(None),
    }
}

/// Binds the accepting endpoint with iroh's standard setup: the public relays and DNS
/// address lookup, so a phone can find this computer from its endpoint id alone.
pub async fn bind(key: SecretKey) -> Result<Endpoint> {
    let mut builder = Endpoint::builder(presets::N0).secret_key(key).alpns(vec![ALPN.to_vec()]);
    if let Some(relay) = custom_relay()? {
        builder = builder.relay_mode(RelayMode::custom([relay]));
    }
    // The relay is reached over HTTPS, so through the proxy when there is one (proxy.rs).
    match crate::proxy::proxy_url().map(|text| (text.parse::<url::Url>(), text)) {
        Some((Ok(url), text)) => {
            info!("link: reaching the relay through the proxy {}", crate::proxy::for_log(&text));
            builder = builder.proxy_url(url);
        }
        Some((Err(error), text)) => warn!("link: the proxy {} is not an address ({error}), so it is not used", crate::proxy::for_log(&text)),
        None if crate::proxy::uses_setup_script() => {
            info!("link: Windows finds its proxy through a setup script, which zone cannot follow. If the relay cannot be reached, set HTTPS_PROXY.")
        }
        None => {}
    }
    // Only the relay, never a direct path: what a network that blocks UDP leaves. For trying
    // that out; zone falls back to the relay by itself on such a network anyway.
    if std::env::var(ENV_RELAY_ONLY).is_ok_and(|value| value == "1") {
        info!("link: relay only ({ENV_RELAY_ONLY}=1): phones reach this computer through the relay");
        builder = builder.clear_ip_transports();
    }
    builder.bind().await.map_err(|e| anyhow!("cannot start the iroh endpoint: {e}"))
}

/// Maximum concurrent incoming handshakes/sessions so a retrying or stale peer cannot spawn
/// unbounded tasks.
const MAX_CONCURRENT_INCOMING: usize = 64;

/// Accepts sessions until the endpoint closes.
pub async fn accept_loop(endpoint: Endpoint, state: Arc<LinkState>) {
    let noise = Arc::new(Mutex::new(HashMap::<String, (std::time::Instant, u64)>::new()));
    let permits = Arc::new(tokio::sync::Semaphore::new(MAX_CONCURRENT_INCOMING));
    while let Some(incoming) = endpoint.accept().await {
        let from = describe_incoming(&incoming.remote_addr());
        let Ok(permit) = permits.clone().try_acquire_owned() else {
            if let Some(earlier) = handshake_noise(&noise, &from) {
                let more = if earlier > 0 { format!(" ({earlier} more from there since the last line about it)") } else { String::new() };
                warn!("link: dropped incoming connection from {from}: too many concurrent handshakes{more}");
            }
            drop(incoming);
            continue;
        };
        let state = state.clone();
        let noise = noise.clone();
        tokio::spawn(async move {
            let _permit = permit;
            let Err(error) = serve_connection(incoming, state).await else { return };
            match error.downcast_ref::<HandshakeFailed>() {
                Some(failed) => {
                    if let Some(earlier) = handshake_noise(&noise, &from) {
                        let more = if earlier > 0 { format!(" ({earlier} more from there since the last line about it)") } else { String::new() };
                        warn!("link: a connection from {from} failed its handshake: {}{more}", failed.0);
                    }
                }
                None => warn!("link: session ended with an error: {error:#}"),
            }
        });
    }
}

/// A connection that never became a session: it failed in the QUIC/TLS handshake, before any
/// endpoint id was proven. Not a paired phone's sync going wrong.
#[derive(Debug)]
struct HandshakeFailed(String);

impl std::fmt::Display for HandshakeFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "handshake failed: {}", self.0)
    }
}

impl std::error::Error for HandshakeFailed {}

/// Where an incoming connection came from, for the log: an address, or an id through the relay.
fn describe_incoming(addr: &iroh::endpoint::IncomingAddr) -> String {
    match addr {
        iroh::endpoint::IncomingAddr::Ip(socket) => socket.to_string(),
        iroh::endpoint::IncomingAddr::Relay { endpoint_id, .. } => format!("{} through the relay", short_id(&endpoint_id.to_string())),
        other => format!("{other:?}"),
    }
}

/// Whether to log a failed handshake from `from`, and how many from there went unsaid since.
/// Something dialing with a stale identity retries every few minutes forever: one line an
/// hour per source says it is there without burying everything else in the log.
fn handshake_noise(noise: &Mutex<HashMap<String, (std::time::Instant, u64)>>, from: &str) -> Option<u64> {
    let Ok(mut noise) = noise.lock() else { return Some(0) };
    if noise.len() > 256 {
        noise.retain(|_, (said, _)| said.elapsed() < Duration::from_secs(3600));
    }
    match noise.get_mut(from) {
        Some((said, unsaid)) if said.elapsed() < Duration::from_secs(3600) => {
            *unsaid += 1;
            None
        }
        Some((said, unsaid)) => {
            let earlier = *unsaid;
            (*said, *unsaid) = (std::time::Instant::now(), 0);
            Some(earlier)
        }
        None => {
            noise.insert(from.to_string(), (std::time::Instant::now(), 0));
            Some(0)
        }
    }
}

async fn serve_connection(incoming: Incoming, state: Arc<LinkState>) -> Result<()> {
    let connection = incoming.await.map_err(|e| anyhow::Error::new(HandshakeFailed(e.to_string())))?;
    let endpoint_id = connection.remote_id().to_string();
    let short = short_id(&endpoint_id);

    let (mut send, mut recv) = tokio::time::timeout(IDLE_TIMEOUT, connection.accept_bi())
        .await
        .map_err(|_| anyhow!("{short} opened no stream"))?
        .map_err(|e| anyhow!("{short} opened no stream: {e}"))?;

    let outcome = session(&connection, &mut send, &mut recv, &state, &endpoint_id).await;
    let _ = send.finish();
    // Give the last frame time to reach the phone before the connection goes away. The
    // phone closes first in the normal case.
    let _ = tokio::time::timeout(Duration::from_secs(5), connection.closed()).await;
    match &outcome {
        Ok(_) => connection.close(0u32.into(), b"done"),
        Err(_) => connection.close(1u32.into(), b"protocol error"),
    }
    outcome
}

/// What the path a connection is using right now looks like from here.
pub fn path_kind(connection: &Connection) -> &'static str {
    let paths = connection.paths();
    let selected = paths.iter().find(|p| p.is_selected());
    match selected {
        Some(p) if p.is_relay() => "relay",
        Some(p) if p.is_ip() => "direct",
        Some(_) => "other",
        None => {
            if paths.iter().any(|p| p.is_ip()) {
                "direct"
            } else if paths.iter().any(|p| p.is_relay()) {
                "relay"
            } else {
                "unknown"
            }
        }
    }
}

async fn refuse(send: &mut SendStream, reason: &str) -> Result<()> {
    codec::write_frame(send, &json!({ "t": "refused", "reason": reason })).await
}

async fn session(
    connection: &Connection,
    send: &mut SendStream,
    recv: &mut RecvStream,
    state: &Arc<LinkState>,
    endpoint_id: &str,
) -> Result<()> {
    let short = short_id(endpoint_id);

    // 1. hello
    let hello = match codec::read_frame(recv, IDLE_TIMEOUT).await {
        Ok(frame) => frame,
        Err(e) => bail!("{short} sent no hello: {e}"),
    };
    if hello.get("t").and_then(Value::as_str) != Some("hello") {
        bail!("{short} did not start with hello");
    }
    let started = std::time::Instant::now();
    let phone_value = hello.get("phone").cloned().unwrap_or(Value::Null);
    let text = |key: &str| phone_value.get(key).and_then(Value::as_str).map(|s| s.chars().take(200).collect::<String>());
    let phone = PhoneInfo { id: text("id"), name: text("name"), app: text("app"), appearance: text("appearance"), accent: text("accent") };
    // A refusal goes in the feed, so an app can say why a phone is not getting through.
    let refused = |reason: &'static str| {
        let db = state.db.clone();
        let fields = json!({ "device": phone.name, "device_id": endpoint_id, "reason": reason });
        blocking(move || {
            events::record(&*db.lock().map_err(poisoned)?, "link_refused", fields);
            Ok(())
        })
    };
    if hello.get("v").and_then(Value::as_i64) != Some(PROTOCOL_VERSION) {
        info!("link: refused {short}: protocol version {} is not {PROTOCOL_VERSION}", hello.get("v").unwrap_or(&Value::Null));
        refused("version").await?;
        return refuse(send, "version").await;
    }
    let pair_secret = hello.get("pair").and_then(Value::as_str).map(str::to_string);
    let offer = pair_secret.as_deref().and_then(crate::db::offer_id);

    // 2. welcome or refused
    let admission = {
        let db = state.db.clone();
        let endpoint_id = endpoint_id.to_string();
        let phone = phone.clone();
        blocking(move || db.lock().map_err(poisoned)?.admit(&endpoint_id, pair_secret.as_deref(), &phone, paths::now_unix())).await?
    };
    let phone_label = phone.name.clone().unwrap_or_else(|| "a phone".to_string());
    match admission {
        Admission::NotPaired => {
            info!("link: refused {short}: not paired");
            refused("not_paired").await?;
            return refuse(send, "not_paired").await;
        }
        Admission::BadSecret => {
            info!("link: refused {short}: pairing secret is wrong, expired or already used");
            refused("bad_secret").await?;
            return refuse(send, "bad_secret").await;
        }
        Admission::Paired => {
            info!("link: paired {phone_label} ({short})");
            let db = state.db.clone();
            let fields = json!({ "device": phone.name, "device_id": endpoint_id, "via": "link", "offer": offer });
            blocking(move || {
                events::record(&*db.lock().map_err(poisoned)?, "paired", fields);
                Ok(())
            })
            .await?;
        }
        Admission::Known => {}
    }

    // A phone that dials again (waking, changing networks, Sync now) replaces the session
    // it already had. Otherwise the new one can be told the computer is busy while the old
    // one sits out its minute of silence, and the items the phone retries have nowhere to land.
    let mut claim = state.live.claim(endpoint_id);
    let _claim = ClaimGuard { state: Arc::clone(state), endpoint_id: endpoint_id.to_string(), generation: claim.generation };
    let _place = match wait_for_place(state, &mut claim.cancel, PLACE_PATIENCE).await {
        Place::Held(permit) => permit,
        Place::Replaced => {
            info!("link: {short} opened a new session, so this one is closing before it began");
            return Ok(());
        }
        Place::Busy => {
            info!("link: refused {short}: busy");
            refused("busy").await?;
            return refuse(send, "busy").await;
        }
    };

    let (database_id, items, resend_all, name) = {
        let db = state.db.clone();
        let own_name = state.computer_name.clone();
        let endpoint_id = endpoint_id.to_string();
        blocking(move || {
            let db = db.lock().map_err(poisoned)?;
            let resend = db.device(&endpoint_id)?.map(|d| d.resend_all).unwrap_or(false);
            Ok((db.database_id()?, db.total_items()?, resend, db.computer_name_or(&own_name)))
        })
        .await?
    };
    let first_path = path_kind(connection);
    let mut welcome = json!({
        "t": "welcome",
        "v": PROTOCOL_VERSION,
        "computer": {
            "id": database_id,
            "name": name,
            "os": std::env::consts::OS,
            "version": env!("CARGO_PKG_VERSION"),
        },
        "items": items,
        "resend_all": resend_all,
    });
    if state.audio.is_some() {
        // A phone sends meeting audio only to a computer that says it keeps it, and only when
        // the person turned that on for this computer.
        welcome["computer"]["audio"] = AudioStore::capability();
    }
    codec::write_frame(send, &welcome).await?;

    // 3. items and acks, until bye
    let mut tally = Tally::default();
    let peer = Peer { connection, state, endpoint_id, phone: &phone };
    let ended = exchange(&peer, send, recv, claim.cancel, &mut tally).await;

    let last_path = path_kind(connection);
    let path = if first_path == last_path { last_path.to_string() } else { format!("{first_path} then {last_path}") };
    let end = match &ended {
        Ok(end) => *end,
        Err(_) => "error",
    };
    {
        let db = state.db.clone();
        let endpoint_id = endpoint_id.to_string();
        let applied = tally.applied;
        let fields = json!({
            "device": phone.name,
            "device_id": endpoint_id,
            "items": applied.stored(),
            "new": applied.new_items(),
            "changed": applied.changed_items(),
            "deleted": applied.deleted_items(),
            "unchanged": applied.unchanged_items(),
            "rejected": tally.rejected,
            "frames": tally.frames,
            "path": path,
            "duration_s": (started.elapsed().as_secs_f64() * 100.0).round() / 100.0,
            "paired": admission == Admission::Paired,
            "end": end,
        });
        let mut fields = fields;
        if tally.audio_offers > 0 {
            // Only said when the phone sent or offered audio, so a session of words alone
            // reads as it always did.
            fields["audio"] = json!({ "received": tally.audio_received, "bytes": tally.audio_bytes, "offered": tally.audio_offers });
        }
        blocking(move || {
            let db = db.lock().map_err(poisoned)?;
            db.record_path(&endpoint_id, last_path, paths::now_unix())?;
            events::record(&db, "link_session", fields);
            Ok(())
        })
        .await?;
    }
    ended?;
    info!(
        "link: {phone_label} ({short}) sent {} items in {} frames, {} new or changed, path: {path}",
        tally.applied.stored(),
        tally.frames,
        tally.applied.changed()
    );
    Ok(())
}

/// When to say in the feed that a phone is in the middle of sending, so an app can show it
/// while it happens (`link_session` comes when it is over).
#[derive(Default)]
struct Sending {
    last_frame: Option<std::time::Instant>,
    said: Option<std::time::Instant>,
}

impl Sending {
    /// A frame of items arrived. True when the feed should say so now.
    fn frame(&mut self, now: std::time::Instant) -> bool {
        let goes_on = self.last_frame.is_some_and(|last| now.duration_since(last) < RECEIVING_GAP);
        self.last_frame = Some(now);
        let due = goes_on && self.said.is_none_or(|said| now.duration_since(said) >= RECEIVING_EVERY);
        if due {
            self.said = Some(now);
        }
        due
    }
}

/// What one session carried.
#[derive(Default)]
struct Tally {
    applied: Applied,
    frames: usize,
    /// Items that could not be stored: no id, kind or time, or a clip over its size limit.
    rejected: usize,
    /// Meeting recordings the phone offered, how many arrived whole, and the audio bytes kept.
    audio_offers: usize,
    audio_received: usize,
    audio_bytes: u64,
}

/// Who is on the other end of an admitted session.
struct Peer<'a> {
    connection: &'a Connection,
    state: &'a Arc<LinkState>,
    endpoint_id: &'a str,
    phone: &'a PhoneInfo,
}

/// The items and acks of a session. Returns how it ended: `bye`, `closed` (the phone went
/// away without saying so) or `idle`.
async fn exchange(
    peer: &Peer<'_>,
    send: &mut SendStream,
    recv: &mut RecvStream,
    mut cancel: watch::Receiver<bool>,
    tally: &mut Tally,
) -> Result<&'static str> {
    let Peer { connection, state, endpoint_id, phone } = *peer;
    let short = short_id(endpoint_id);
    let mut seen_path = path_kind(connection).to_string();
    // The recording this session is receiving: its meeting and the hash it was offered under.
    let mut receiving: Option<(String, String)> = None;
    let mut sending = Sending::default();
    loop {
        let frame = tokio::select! {
            biased;
            changed = cancel.changed() => {
                // `Err` means the claim was dropped, which is the same handoff: this session
                // is no longer the one the phone is using. A value that is still false is not.
                if changed.is_err() || *cancel.borrow() {
                    info!("link: {short} opened a new session, so this one is closing");
                    return Ok("replaced");
                }
                continue;
            }
            result = codec::read_frame(recv, IDLE_TIMEOUT) => result,
        };
        let frame = match frame {
            Ok(frame) => frame,
            // The phone went away without bye. Everything acked is already on disk.
            Err(FrameError::Closed) => return Ok("closed"),
            Err(FrameError::Idle) => {
                info!("link: {short} was silent for {} seconds, closing", IDLE_TIMEOUT.as_secs());
                return Ok("idle");
            }
            Err(e) => bail!("{short}: {e}"),
        };
        match frame.get("t").and_then(Value::as_str) {
            // A phone that keeps the session open proves the path is still there. `n`, when
            // it is a string or a number, is echoed so the phone can match the answer.
            Some("ping") => codec::write_frame(send, &pong_for(&frame)).await?,
            Some("items") => {
                let seq = frame.get("seq").cloned().unwrap_or(Value::Null);
                let list = frame.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
                let mut parsed = Vec::with_capacity(list.len());
                let mut rejected = 0usize;
                for value in &list {
                    match Item::from_json(value) {
                        Ok(item) => parsed.push(item),
                        Err(_) => rejected += 1,
                    }
                }
                let applied = {
                    let db = state.db.clone();
                    let endpoint_id = endpoint_id.to_string();
                    let device_id = phone.id.clone();
                    let path = path_kind(connection);
                    let phone_name = phone.name.clone();
                    let still_sending = sending.frame(std::time::Instant::now());
                    blocking(move || {
                        let now = paths::now_unix();
                        let mut db = db.lock().map_err(poisoned)?;
                        let delivery = Delivery { carrier: Carrier::Link, device_id: device_id.as_deref(), received_at: now };
                        // Committed and synced to disk before the ack is written.
                        let (applied, changed) = db.apply_items_durable(&parsed, &delivery)?;
                        // Counts what was new to this library, so sending an item twice counts once.
                        db.record_delivery(&endpoint_id, applied.changed(), Some(path), now)?;
                        // A clip the person just sent goes in the feed, and on the clipboard
                        // when they turned that on.
                        let arrival = crate::clip::Arrival { carrier: Carrier::Link, device: phone_name.as_deref(), device_id: Some(&endpoint_id), now };
                        crate::clip::arrived(&db, &parsed, &changed, &arrival);
                        if still_sending {
                            events::record(&db, "link_receiving", json!({ "device": phone_name, "device_id": endpoint_id }));
                        }
                        Ok(applied)
                    })
                    .await?
                };
                tally.applied.add(&applied);
                tally.frames += 1;
                tally.rejected += rejected;
                if applied.deletions > 0 {
                    // A meeting deleted on the phone takes its recording with it, now.
                    sweep_audio(state, &short).await;
                }
                let mut ack = json!({ "t": "ack", "seq": seq, "stored": applied.stored() });
                if rejected > 0 {
                    // Items without an id, kind or time, and clips over their size limit, cannot
                    // be stored. Saying so lets the phone log it. They still count as handled, so they are not sent forever.
                    ack["rejected"] = json!(rejected);
                    warn!("link: {short} sent {rejected} items that could not be read (frame {seq})");
                }
                codec::write_frame(send, &ack).await?;
                // The path can move from the relay to a direct route during one session.
                // Recording it as it changes is what the menu reads between frames.
                let path = path_kind(connection);
                if path != seen_path {
                    seen_path = path.to_string();
                    let db = state.db.clone();
                    let endpoint_id = endpoint_id.to_string();
                    let recorded = seen_path.clone();
                    if let Err(error) = blocking(move || {
                        db.lock().map_err(poisoned)?.record_path(&endpoint_id, &recorded, paths::now_unix())?;
                        Ok(())
                    })
                    .await
                    {
                        warn!("link: {short} changed path to {seen_path}, which was not recorded: {error:#}");
                    }
                }
            }
            Some("reconcile") => {
                let kinds = live_ids(&frame).with_context(|| format!("{short} sent a damaged reconcile, and nothing was removed"))?;
                let db = state.db.clone();
                let device_id = phone.id.clone();
                let endpoint_id = endpoint_id.to_string();
                let phone_name = phone.name.clone();
                let pruned = blocking(move || {
                    let now = paths::now_unix();
                    let mut db = db.lock().map_err(poisoned)?;
                    let pruned = db.reconcile_live_ids_durable(device_id.as_deref(), &kinds, now)?;
                    if pruned > 0 {
                        events::record(
                            &db,
                            "link_reconciled",
                            json!({ "device": phone_name, "device_id": endpoint_id, "pruned": pruned }),
                        );
                    }
                    Ok(pruned)
                })
                .await?;
                if pruned > 0 {
                    tally.applied.deletions += pruned;
                    tally.applied.removed += pruned;
                    info!("link: {short} reconciled {pruned} deleted items");
                    sweep_audio(state, &short).await;
                }
            }
            // Meeting audio (PROTOCOL.md, "Meeting audio"). A zone that keeps none never said
            // so in its welcome, and ignores these like any message it does not know.
            Some("audio_list") if state.audio.is_some() => {
                let reply = audio_held(state, phone.id.clone()).await?;
                codec::write_frame(send, &reply).await?;
            }
            Some("audio_offer") if state.audio.is_some() => {
                tally.audio_offers += 1;
                let (reply, accepted) = audio_offer(state, &frame, phone.id.clone()).await?;
                receiving = accepted;
                codec::write_frame(send, &reply).await?;
            }
            Some("audio_chunk") if state.audio.is_some() => {
                let (reply, kept, done) = audio_chunk(state, &frame, receiving.as_ref()).await?;
                tally.audio_bytes += kept;
                if done {
                    tally.audio_received += 1;
                    if let Some((id, _)) = receiving.take() {
                        info!("link: {short} sent the recording of meeting {}", short_id(&id));
                    }
                }
                codec::write_frame(send, &reply).await?;
            }
            Some("bye") => return Ok("bye"),
            // A message from a newer phone that this version does not know.
            _ => {}
        }
    }
}

/// Removes recordings whose meeting is gone. A failure is logged: the hourly sweep tries
/// again, and a recording whose meeting is gone is not served in the meantime.
async fn sweep_audio(state: &Arc<LinkState>, short: &str) {
    let Some(audio) = state.audio.clone() else { return };
    let db = state.db.clone();
    match blocking(move || audio.sweep(&db, paths::now_unix())).await {
        Ok(swept) if swept.any() => info!("link: {short} removed {} recordings with their meetings", swept.recordings + swept.partial),
        Ok(_) => {}
        Err(error) => warn!("link: recordings of deleted meetings were not removed: {error:#}"),
    }
}

/// The answer to `audio_list`: what this computer holds from this phone.
async fn audio_held(state: &Arc<LinkState>, device_id: Option<String>) -> Result<Value> {
    let Some(audio) = state.audio.clone() else { bail!("this computer keeps no audio") };
    let db = state.db.clone();
    let (held, partial) = blocking(move || audio.held(&db, device_id.as_deref())).await?;
    Ok(json!({ "t": "audio_held", "held": held, "partial": partial }))
}

/// The answer to `audio_offer`, and the recording this session now receives, if any.
async fn audio_offer(state: &Arc<LinkState>, frame: &Value, device_id: Option<String>) -> Result<(Value, Option<(String, String)>)> {
    let Some(audio) = state.audio.clone() else { bail!("this computer keeps no audio") };
    let id = frame.get("id").cloned().filter(Value::is_string).unwrap_or(Value::Null);
    let Some(offer) = audio::offer_from_json(frame) else {
        return Ok((json!({ "t": "audio_ready", "id": id, "refused": audio::Refusal::BadOffer.as_str() }), None));
    };
    let db = state.db.clone();
    let asked = offer.clone();
    let ready = blocking(move || audio.offer(&db, &asked, audio::Sender { device_id: device_id.as_deref(), carrier: Carrier::Link.as_str() }, paths::now_unix())).await?;
    Ok(match ready {
        Ready::From(offset) => (json!({ "t": "audio_ready", "id": offer.id, "offset": offset }), Some((offer.id, offer.sha256))),
        Ready::Done => (json!({ "t": "audio_ready", "id": offer.id, "done": true }), None),
        Ready::Refused(why) => (json!({ "t": "audio_ready", "id": offer.id, "refused": why.as_str() }), None),
    })
}

/// The answer to `audio_chunk`, the bytes kept, and whether the recording is now whole.
async fn audio_chunk(state: &Arc<LinkState>, frame: &Value, receiving: Option<&(String, String)>) -> Result<(Value, u64, bool)> {
    let Some(audio) = state.audio.clone() else { bail!("this computer keeps no audio") };
    let id = frame.get("id").and_then(Value::as_str).map(|id| id.trim().to_ascii_uppercase()).unwrap_or_default();
    let refused = |why: audio::Refusal, offset: u64| json!({ "t": "audio_ack", "id": id, "error": why.as_str(), "offset": offset });
    let Some((_, sha256)) = receiving.filter(|(offered, _)| *offered == id) else {
        return Ok((refused(audio::Refusal::NoOffer, 0), 0, false));
    };
    let offset = frame.get("offset").and_then(Value::as_u64);
    // Decoded off the async threads: a piece is a quarter of a megabyte of base64.
    let text = frame.get("data").and_then(Value::as_str).map(str::to_string);
    let db = state.db.clone();
    let (id_for_store, sha256) = (id.clone(), sha256.clone());
    let stored = blocking(move || {
        let (Some(offset), Some(data)) = (offset, text.as_deref().and_then(audio::decode_base64)) else {
            return Ok((Stored::Refused { why: audio::Refusal::BadChunk, offset: u64::MAX }, 0));
        };
        let stored = audio.chunk(&db, &id_for_store, &sha256, offset, &data, paths::now_unix())?;
        Ok((stored, data.len() as u64))
    })
    .await?;
    Ok(match stored {
        (Stored::Next(next), kept) => (json!({ "t": "audio_ack", "id": id, "offset": next }), kept, false),
        (Stored::Done, kept) => (json!({ "t": "audio_ack", "id": id, "done": true }), kept, true),
        // A piece that could not be read at all says nothing about where the file stands.
        (Stored::Refused { why, offset: u64::MAX }, _) => (json!({ "t": "audio_ack", "id": id, "error": why.as_str() }), 0, false),
        (Stored::Refused { why, offset }, _) => (refused(why, offset), 0, false),
    })
}

pub fn short_id(endpoint_id: &str) -> String {
    endpoint_id.chars().take(10).collect()
}

/// The answer to a `ping`. A string or number `n` is echoed; anything else is left out.
fn pong_for(frame: &Value) -> Value {
    let mut pong = json!({ "t": "pong" });
    if let Some(nonce) = frame.get("n").filter(|nonce| nonce.is_string() || nonce.is_number()) {
        pong["n"] = nonce.clone();
    }
    pong
}

fn poisoned<T>(_: std::sync::PoisonError<T>) -> anyhow::Error {
    anyhow!("the library is unavailable after an earlier failure")
}

/// How the wait for a place among the sessions ended.
enum Place<'a> {
    Held(tokio::sync::SemaphorePermit<'a>),
    /// The phone dialed again meanwhile: the newer session is the one it uses.
    Replaced,
    /// Every place stayed taken.
    Busy,
}

/// Waits up to `patience` for one of the [`MAX_SESSIONS`] places. A session replaced while it
/// waits leaves the queue at once, and is never told the computer is busy: its phone is
/// already being served.
async fn wait_for_place<'a>(state: &'a LinkState, cancel: &mut watch::Receiver<bool>, patience: Duration) -> Place<'a> {
    tokio::select! {
        biased;
        _ = cancel.wait_for(|replaced| *replaced) => Place::Replaced,
        place = tokio::time::timeout(patience, state.sessions.acquire()) => match place {
            Ok(Ok(permit)) => Place::Held(permit),
            _ => Place::Busy,
        },
    }
}

/// The kinds a `reconcile` carries. Both are always there, an empty list included.
const RECONCILED_KINDS: [&str; 2] = ["note", "meeting"];

/// The ids in a `reconcile` frame, or why the frame cannot be trusted.
///
/// Whatever is missing from these lists gets deleted, so nothing here is guessed or passed
/// over: a missing list, or one entry that is not an id, refuses the whole frame. An empty list
/// is a real answer (the phone has none left). Other kinds are ignored, as PROTOCOL.md says.
fn live_ids(frame: &Value) -> Result<BTreeMap<String, Vec<String>>> {
    let kinds = frame.get("kinds").and_then(Value::as_object).context("`kinds` is not an object")?;
    let mut live = BTreeMap::new();
    for kind in RECONCILED_KINDS {
        let list = kinds.get(kind).with_context(|| format!("`kinds` has no `{kind}`"))?;
        let list = list.as_array().with_context(|| format!("`{kind}` is not an array"))?;
        let ids = list
            .iter()
            .enumerate()
            .map(|(at, id)| {
                let id = id.as_str().filter(|id| db::is_live_id(id));
                id.map(str::to_string).with_context(|| format!("entry {at} of `{kind}` is not an id"))
            })
            .collect::<Result<Vec<_>>>()?;
        live.insert(kind.to_string(), ids);
    }
    Ok(live)
}

/// Runs database work off the async threads.
async fn blocking<T, F>(work: F) -> Result<T>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T> + Send + 'static,
{
    tokio::task::spawn_blocking(work).await.map_err(|e| anyhow!("database task failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_wrong_key_never_replaces_a_known_identity() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let db = Db::open(&paths::database(dir)).unwrap();
        let key = load_or_create_key(dir, &db).unwrap();
        let path = paths::secret_key(dir);
        let saved = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!(load_or_create_key(dir, &db).unwrap_err().to_string().contains("endpoint.key is missing"));
        assert!(!path.exists());
        paths::write_private(&path, "ab".repeat(32).as_bytes()).unwrap();
        assert!(load_or_create_key(dir, &db).is_err());
        paths::write_private(&path, &saved).unwrap();
        assert_eq!(load_or_create_key(dir, &db).unwrap().public(), key.public());
    }

    #[test]
    fn legacy_paired_library_also_requires_its_key() {
        let temp = tempfile::tempdir().unwrap();
        let mut db = Db::open_in_memory().unwrap();
        let secret = "ab".repeat(32);
        db.create_offer(&secret, 1.0, 600.0).unwrap();
        db.admit("phone", Some(&secret), &PhoneInfo::default(), 2.0).unwrap();
        assert!(load_or_create_key(temp.path(), &db).is_err());
        assert!(!paths::secret_key(temp.path()).exists());
    }

    #[test]
    fn a_failed_handshake_is_said_once_an_hour_per_source() {
        let noise = Mutex::new(HashMap::new());
        assert_eq!(handshake_noise(&noise, "10.0.0.9:5000"), Some(0));
        assert_eq!(handshake_noise(&noise, "10.0.0.9:5000"), None);
        assert_eq!(handshake_noise(&noise, "10.0.0.9:5000"), None);
        // Another source is its own line.
        assert_eq!(handshake_noise(&noise, "abcdef0123 through the relay"), Some(0));
        // An hour on, the next one is said with how many went unsaid.
        // (A machine up for less than an hour cannot have an Instant that old; skip the rest.)
        let Some(old) = std::time::Instant::now().checked_sub(Duration::from_secs(3601)) else { return };
        noise.lock().unwrap().get_mut("10.0.0.9:5000").unwrap().0 = old;
        assert_eq!(handshake_noise(&noise, "10.0.0.9:5000"), Some(2));
        assert_eq!(handshake_noise(&noise, "10.0.0.9:5000"), None);
    }

    #[tokio::test]
    async fn a_new_session_from_the_same_phone_ends_the_one_it_replaces() {
        let sessions = Sessions::new();
        let first = sessions.claim("phone");
        let mut waiting = first.cancel;
        let second = sessions.claim("phone");
        waiting.changed().await.expect("the first session is told to close");
        assert!(*waiting.borrow());
        // The session that was replaced must not clear the one that replaced it.
        sessions.release("phone", first.generation);
        let mut still = second.cancel;
        let other = sessions.claim("other");
        tokio::time::timeout(Duration::from_millis(40), still.changed()).await.expect_err("another phone does not close this session");
        assert!(!*still.borrow());
        sessions.release("phone", second.generation);
        sessions.release("other", other.generation);
    }

    #[tokio::test]
    async fn three_phones_stay_up_while_one_of_them_reconnects() {
        let sessions = Sessions::new();
        let mut first = sessions.claim("phone-a");
        let second = sessions.claim("phone-b");
        let third = sessions.claim("phone-c");
        let _again = sessions.claim("phone-a");
        first.cancel.changed().await.unwrap();
        assert!(*first.cancel.borrow());
        assert!(!*second.cancel.borrow());
        assert!(!*third.cancel.borrow());
    }

    // ------------------------------------------------------------ meeting audio

    const MEETING: &str = "9F1C2E6A-0000-4000-8000-000000000001";

    /// A link state with one meeting in its library and a recordings folder of its own.
    fn audio_state() -> (Arc<LinkState>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("zone-link-audio-{}", paths::new_uuid()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut db = Db::open_in_memory().unwrap();
        let meeting = Item::from_json(&json!({ "id": MEETING, "kind": "meeting", "created_at": 1.0, "updated_at": 2.0, "text": "Ada: hello" })).unwrap();
        db.apply_items(&[meeting], &Delivery { carrier: Carrier::Link, device_id: Some("PHONE"), received_at: 3.0 }).unwrap();
        let state = LinkState::new(Arc::new(Mutex::new(db)), "desk".to_string(), Some(AudioStore::open(&dir).unwrap()));
        (state, dir)
    }

    fn mp4(bytes: usize) -> Vec<u8> {
        let mut file = vec![0, 0, 0, 12];
        file.extend_from_slice(b"ftypM4A ");
        file.extend((0..bytes.saturating_sub(12)).map(|i| (i * 31 % 251) as u8));
        file
    }

    fn offer_frame(file: &[u8]) -> Value {
        json!({ "t": "audio_offer", "id": MEETING, "bytes": file.len(), "sha256": audio::sha256_hex(file), "mime": "audio/mp4", "duration_s": 4.0 })
    }

    #[tokio::test]
    async fn a_recording_is_offered_sent_in_pieces_and_acked_when_whole() {
        let (state, dir) = audio_state();
        let phone = Some("PHONE".to_string());
        assert_eq!(audio_held(&state, phone.clone()).await.unwrap(), json!({ "t": "audio_held", "held": {}, "partial": {} }));
        let file = mp4(3_000);
        let (ready, receiving) = audio_offer(&state, &offer_frame(&file), phone.clone()).await.unwrap();
        assert_eq!(ready, json!({ "t": "audio_ready", "id": MEETING, "offset": 0 }));
        let piece = |offset: usize, end: usize| json!({ "t": "audio_chunk", "id": MEETING, "offset": offset, "data": audio::encode_base64(&file[offset..end]) });
        let (ack, kept, done) = audio_chunk(&state, &piece(0, 2_000), receiving.as_ref()).await.unwrap();
        assert_eq!((ack, kept, done), (json!({ "t": "audio_ack", "id": MEETING, "offset": 2_000 }), 2_000, false));
        let (ack, kept, done) = audio_chunk(&state, &piece(2_000, 3_000), receiving.as_ref()).await.unwrap();
        assert_eq!((ack, kept, done), (json!({ "t": "audio_ack", "id": MEETING, "done": true }), 1_000, true));
        let held = audio_held(&state, phone.clone()).await.unwrap();
        assert_eq!(held["held"][MEETING], audio::sha256_hex(&file));
        // Offered again it is already here, and this session receives nothing.
        let (ready, receiving) = audio_offer(&state, &offer_frame(&file), phone).await.unwrap();
        assert_eq!((ready, receiving), (json!({ "t": "audio_ready", "id": MEETING, "done": true }), None));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn pieces_that_cannot_be_trusted_are_refused_and_change_nothing() {
        let (state, dir) = audio_state();
        let phone = Some("PHONE".to_string());
        let file = mp4(3_000);
        let good = json!({ "t": "audio_chunk", "id": MEETING, "offset": 0, "data": audio::encode_base64(&file) });
        // A piece before any offer.
        let (ack, kept, done) = audio_chunk(&state, &good, None).await.unwrap();
        assert_eq!((ack, kept, done), (json!({ "t": "audio_ack", "id": MEETING, "error": "no_offer", "offset": 0 }), 0, false));
        // An offer that is not one: another mime, no hash, a size that is not a number.
        for bad in [
            json!({ "t": "audio_offer", "id": MEETING, "bytes": 10, "sha256": "ab".repeat(32), "mime": "text/html" }),
            json!({ "t": "audio_offer", "id": MEETING, "bytes": 10, "mime": "audio/mp4" }),
            json!({ "t": "audio_offer", "id": MEETING, "bytes": "ten", "sha256": "ab".repeat(32), "mime": "audio/mp4" }),
            json!({ "t": "audio_offer", "id": { "a": 1 }, "bytes": 10, "sha256": "ab".repeat(32), "mime": "audio/mp4" }),
        ] {
            let (ready, receiving) = audio_offer(&state, &bad, phone.clone()).await.unwrap();
            assert_eq!((ready["refused"].as_str(), receiving), (Some("bad_offer"), None), "{bad}");
        }
        // An id that is a path is refused before anything is looked up.
        let path = json!({ "t": "audio_offer", "id": "../../../zone.db", "bytes": 10, "sha256": "ab".repeat(32), "mime": "audio/mp4" });
        assert_eq!(audio_offer(&state, &path, phone.clone()).await.unwrap().0["refused"], "bad_offer");
        // Too large, and another phone's meeting.
        let large = json!({ "t": "audio_offer", "id": MEETING, "bytes": audio::MAX_BYTES + 1, "sha256": "ab".repeat(32), "mime": "audio/mp4" });
        assert_eq!(audio_offer(&state, &large, phone.clone()).await.unwrap().0["refused"], "too_large");
        assert_eq!(audio_offer(&state, &offer_frame(&file), Some("OTHER-PHONE".to_string())).await.unwrap().0["refused"], "unknown_item");

        let (_, receiving) = audio_offer(&state, &offer_frame(&file), phone.clone()).await.unwrap();
        let receiving = receiving.unwrap();
        // A piece for another meeting than the one offered, data that is not base64, no
        // offset, a negative offset, no data.
        let other = json!({ "t": "audio_chunk", "id": "9F1C2E6A-0000-4000-8000-000000000002", "offset": 0, "data": audio::encode_base64(&file) });
        assert_eq!(audio_chunk(&state, &other, Some(&receiving)).await.unwrap().0["error"], "no_offer");
        for bad in [
            json!({ "t": "audio_chunk", "id": MEETING, "offset": 0, "data": "not base64 at all!" }),
            json!({ "t": "audio_chunk", "id": MEETING, "data": audio::encode_base64(&file) }),
            json!({ "t": "audio_chunk", "id": MEETING, "offset": -1, "data": audio::encode_base64(&file) }),
            json!({ "t": "audio_chunk", "id": MEETING, "offset": 0 }),
            json!({ "t": "audio_chunk", "id": MEETING, "offset": 0, "data": 7 }),
        ] {
            let (ack, kept, done) = audio_chunk(&state, &bad, Some(&receiving)).await.unwrap();
            assert_eq!((ack, kept, done), (json!({ "t": "audio_ack", "id": MEETING, "error": "bad_chunk" }), 0, false), "{bad}");
        }
        // A piece at the wrong place says where the file stands.
        let skipped = json!({ "t": "audio_chunk", "id": MEETING, "offset": 500, "data": audio::encode_base64(&file[500..]) });
        assert_eq!(audio_chunk(&state, &skipped, Some(&receiving)).await.unwrap().0, json!({ "t": "audio_ack", "id": MEETING, "error": "offset", "offset": 0 }));
        // None of it left a byte behind, and the right pieces still arrive after all of it.
        assert_eq!(std::fs::metadata(dir.join("audio").join(format!("{MEETING}.part"))).unwrap().len(), 0);
        assert!(audio_chunk(&state, &good, Some(&receiving)).await.unwrap().2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_zone_that_keeps_no_audio_holds_nothing_to_send_to() {
        let state = LinkState::new(Arc::new(Mutex::new(Db::open_in_memory().unwrap())), "desk".to_string(), None);
        // The session never calls these without a store (see `exchange`); they fail closed.
        assert!(audio_held(&state, None).await.is_err());
        assert!(audio_offer(&state, &json!({}), None).await.is_err());
        assert!(audio_chunk(&state, &json!({}), None).await.is_err());
    }

    #[test]
    fn a_ping_is_answered_and_its_number_comes_back() {
        assert_eq!(pong_for(&json!({ "t": "ping", "n": 3 }))["n"], 3);
        assert_eq!(pong_for(&json!({ "t": "ping", "n": "a" }))["n"], "a");
        assert!(pong_for(&json!({ "t": "ping" })).get("n").is_none());
        assert!(pong_for(&json!({ "t": "ping", "n": { "no": true } })).get("n").is_none());
    }

    #[tokio::test]
    async fn a_session_replaced_while_it_waits_for_a_place_leaves_at_once() {
        let state = LinkState::new(Arc::new(Mutex::new(Db::open_in_memory().unwrap())), "desk".to_string(), None);
        let every_place = state.sessions.acquire_many(MAX_SESSIONS as u32).await.unwrap();
        let mut first = state.live.claim("phone");
        let waiting = tokio::spawn({
            let state = Arc::clone(&state);
            async move { matches!(wait_for_place(&state, &mut first.cancel, Duration::from_secs(60)).await, Place::Replaced) }
        });
        tokio::time::sleep(Duration::from_millis(20)).await;
        let mut second = state.live.claim("phone");
        assert!(tokio::time::timeout(Duration::from_secs(5), waiting).await.expect("it left the queue").unwrap());

        // With every place taken the newer one is told so; with one free it gets in.
        assert!(matches!(wait_for_place(&state, &mut second.cancel, Duration::from_millis(20)).await, Place::Busy));
        drop(every_place);
        let place = wait_for_place(&state, &mut second.cancel, Duration::from_millis(20)).await;
        assert!(matches!(place, Place::Held(_)));

        // Replaced after it got its place: the session itself still hears of it.
        let _third = state.live.claim("phone");
        assert!(*second.cancel.borrow());
        // Replaced before it even asked: it takes no place, though one is free.
        assert!(matches!(wait_for_place(&state, &mut second.cancel, Duration::from_millis(20)).await, Place::Replaced));
        assert_eq!(state.sessions.available_permits(), MAX_SESSIONS - 1);
    }

    #[test]
    fn a_long_send_is_said_while_it_lasts_and_a_short_one_is_not() {
        let start = std::time::Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let mut sending = Sending::default();
        // One frame is over before anyone could look. The second says there is more.
        assert_eq!([0, 0, 1, 3].map(|s| sending.frame(at(s))), [false, true, false, false]);
        // Said again while it goes on, but not for every frame.
        assert_eq!([4, 5, 8].map(|s| sending.frame(at(s))), [true, false, true]);
        // A phone that keeps its session open and sends one thing a minute is not sending.
        assert_eq!([60, 120, 180].map(|s| sending.frame(at(s))), [false, false, false]);
    }

    #[test]
    fn a_reconcile_is_taken_whole_or_not_at_all() {
        let read = |kinds: Value| live_ids(&json!({ "t": "reconcile", "kinds": kinds }));
        let both = read(json!({ "note": ["N1", "N2"], "meeting": ["M1"] })).unwrap();
        assert_eq!((both["note"].as_slice(), both["meeting"].as_slice()), (&["N1".to_string(), "N2".to_string()][..], &["M1".to_string()][..]));
        // None left is a real answer, and a kind this computer does not reconcile is ignored.
        let none = read(json!({ "note": [], "meeting": [], "clip": "whatever" })).unwrap();
        assert_eq!((none.len(), none["note"].len(), none["meeting"].len()), (2, 0, 0));

        assert!(live_ids(&json!({ "t": "reconcile" })).is_err());
        for bad in [
            Value::Null,
            json!([]),
            json!({}),
            json!({ "note": [] }),
            json!({ "meeting": [] }),
            json!({ "note": null, "meeting": [] }),
            json!({ "note": "N1", "meeting": [] }),
            json!({ "note": { "0": "N1" }, "meeting": [] }),
            json!({ "note": ["N1", 7], "meeting": [] }),
            json!({ "note": ["N1", null], "meeting": [] }),
            json!({ "note": ["N1", ["N2"]], "meeting": [] }),
            json!({ "note": ["N1", ""], "meeting": [] }),
            json!({ "note": ["N1"], "meeting": ["  "] }),
            json!({ "note": ["N".repeat(129)], "meeting": [] }),
        ] {
            assert!(read(bad.clone()).is_err(), "{bad}");
        }
        // What is wrong is said without repeating what was sent.
        let error = format!("{:#}", read(json!({ "note": ["N1", { "secret": 1 }], "meeting": [] })).unwrap_err());
        assert_eq!(error, "entry 1 of `note` is not an id");
    }
}
