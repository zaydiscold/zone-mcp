//! Meeting recordings a phone sent (PROTOCOL.md, "Meeting audio").
//!
//! A recording is one file in the data directory's `audio` folder, named by the meeting's id.
//! Everything a phone says about one is treated as untrusted:
//!
//! - an id is used as a file name only when it is a plain UUID, so no id can name a path;
//! - sizes and offsets are bounded, and a piece must start exactly where the file ends;
//! - a recording becomes playable only after the whole file on disk hashes to what the phone
//!   said, and then by an atomic rename, so the page never plays half of one;
//! - files and the folder are readable by their owner only;
//! - a recording is kept only while its meeting is: [`AudioStore::sweep`] removes the rest.
//!
//! The lock order is this store's own gate first, then the library. Nothing here is called
//! with the library locked.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use anyhow::{Context, Result, anyhow};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::db::{Db, Recording, RecordingOwner};
use crate::paths;

/// The version of the audio messages this zone speaks.
pub const VERSION: i64 = 1;
/// The largest recording kept: about a day of speech at the phone's bitrate.
pub const MAX_BYTES: u64 = 256 * 1024 * 1024;
/// The piece size the welcome asks phones to use.
pub const MAX_CHUNK: usize = 256 * 1024;
/// The largest piece accepted from any carrier.
pub const HARD_CHUNK: usize = 1024 * 1024;
/// The only kind of file kept: AAC in an MPEG-4 container.
pub const MIME: &str = "audio/mp4";
/// A recording that stopped arriving this long ago is cleared away.
pub const STALE_SECONDS: f64 = 7.0 * 86400.0;

/// What a phone says about a recording before sending it.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    /// The meeting's item id.
    pub id: String,
    pub bytes: u64,
    /// Lowercase hex SHA-256 of the whole file.
    pub sha256: String,
    pub duration_s: Option<f64>,
}

/// Who is sending, for the meeting's own phone to be the only one that can.
#[derive(Clone, Copy, Debug)]
pub struct Sender<'a> {
    /// The phone's install id, when it said one.
    pub device_id: Option<&'a str>,
    pub carrier: &'static str,
}

/// Why an offer or a piece was turned down. The text is what the phone is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The offer itself cannot be read: no id, a mime other than [`MIME`], a hash that is
    /// not one, a size of nothing.
    BadOffer,
    /// Larger than [`MAX_BYTES`], or a piece that runs past the size offered.
    TooLarge,
    /// This computer holds no such meeting from this phone.
    UnknownItem,
    /// The person removed the meeting from this computer.
    Removed,
    /// A piece for a recording that was never offered, or offered with another hash.
    NoOffer,
    /// A piece that does not start where the file ends.
    Offset,
    /// A piece that is empty, too large, or not base64.
    BadChunk,
    /// The whole file does not hash to what was offered. It was thrown away.
    Hash,
    /// The whole file hashes right and is not an MPEG-4 file. It was thrown away.
    NotAudio,
}

impl Refusal {
    pub fn as_str(self) -> &'static str {
        match self {
            Refusal::BadOffer => "bad_offer",
            Refusal::TooLarge => "too_large",
            Refusal::UnknownItem => "unknown_item",
            Refusal::Removed => "removed",
            Refusal::NoOffer => "no_offer",
            Refusal::Offset => "offset",
            Refusal::BadChunk => "bad_chunk",
            Refusal::Hash => "hash",
            Refusal::NotAudio => "not_audio",
        }
    }
}

/// The answer to an offer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ready {
    /// Send from this offset.
    From(u64),
    /// This exact recording is already here and playable.
    Done,
    Refused(Refusal),
}

/// The answer to a piece.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stored {
    /// Kept. The next piece starts here.
    Next(u64),
    /// That was the last piece. The file was verified and is playable.
    Done,
    /// Not kept. `offset` is where the next piece must start (0 after the file was thrown away).
    Refused { why: Refusal, offset: u64 },
}

/// What became of a piece that arrived all at once, outside a session (a flash).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// The recording is whole, verified and playable.
    Whole,
    /// Not whole yet. This many bytes of it are here.
    Part(u64),
    /// Nothing of this piece was kept.
    Refused(Refusal),
}

/// What a sweep cleared away.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Swept {
    /// Playable recordings whose meeting is gone.
    pub recordings: usize,
    /// Recordings that stopped arriving, or whose meeting is gone.
    pub partial: usize,
    /// Files in the folder that no row accounts for.
    pub stray: usize,
}

impl Swept {
    pub fn any(&self) -> bool {
        self.recordings + self.partial + self.stray > 0
    }
}

/// A playable recording, opened.
pub struct Playable {
    pub file: File,
    pub recording: Recording,
}

/// The recordings folder.
pub struct AudioStore {
    dir: PathBuf,
    /// Held by everything that changes a file here, so two sessions cannot write one file.
    gate: Mutex<()>,
}

impl AudioStore {
    /// The store inside a data directory, with its folder created and private.
    pub fn open(data_dir: &Path) -> Result<Arc<AudioStore>> {
        let dir = data_dir.join("audio");
        std::fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
        paths::restrict_dir(&dir);
        Ok(Arc::new(AudioStore { dir, gate: Mutex::new(()) }))
    }

    /// What the welcome says about audio, for a phone to know this computer keeps it.
    pub fn capability() -> Value {
        json!({ "v": VERSION, "max_bytes": MAX_BYTES, "max_chunk": MAX_CHUNK, "flash": true })
    }

    fn gate(&self) -> MutexGuard<'_, ()> {
        // A panic while writing leaves at worst a partial file, which the next offer or the
        // next sweep deals with, so the lock is still good.
        self.gate.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn playable_path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.m4a"))
    }

    fn partial_path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.part"))
    }

    /// What this computer holds from one phone: playable recordings by meeting id with their
    /// hash, and those partly arrived with the hash they were offered under and how much is
    /// here. A phone reads this to know what is left to send.
    pub fn held(&self, db: &Mutex<Db>, device_id: Option<&str>) -> Result<(BTreeMap<String, String>, BTreeMap<String, Value>)> {
        let _gate = self.gate();
        let db = lock(db)?;
        let mut held = BTreeMap::new();
        let mut partial = BTreeMap::new();
        for recording in db.recordings()? {
            let RecordingOwner::Live { device_id: owner } = db.recording_owner(&recording.id)? else { continue };
            if !same_phone(owner.as_deref(), device_id) {
                continue;
            }
            if recording.complete {
                if file_len(&self.playable_path(&recording.id)) == Some(recording.bytes) {
                    held.insert(recording.id, recording.sha256);
                }
            } else if let Some(offset) = file_len(&self.partial_path(&recording.id)).filter(|len| *len <= recording.bytes) {
                partial.insert(recording.id, json!({ "sha256": recording.sha256, "bytes": recording.bytes, "offset": offset }));
            }
        }
        Ok((held, partial))
    }

    /// A phone offers a recording. Says where to send from, that it is already here, or why not.
    pub fn offer(&self, db: &Mutex<Db>, offer: &Offer, sender: Sender<'_>, now: f64) -> Result<Ready> {
        if !is_item_id(&offer.id) || !is_sha256(&offer.sha256) || offer.bytes == 0 || offer.duration_s.is_some_and(|d| !d.is_finite() || d < 0.0) {
            return Ok(Ready::Refused(Refusal::BadOffer));
        }
        if offer.bytes > MAX_BYTES {
            return Ok(Ready::Refused(Refusal::TooLarge));
        }
        let _gate = self.gate();
        let (owner, playable, arriving) = {
            let db = lock(db)?;
            (db.recording_owner(&offer.id)?, db.recording(&offer.id, true)?, db.recording(&offer.id, false)?)
        };
        match owner {
            RecordingOwner::Live { device_id } if same_phone(device_id.as_deref(), sender.device_id) => {}
            RecordingOwner::Removed => return Ok(Ready::Refused(Refusal::Removed)),
            _ => return Ok(Ready::Refused(Refusal::UnknownItem)),
        }
        let playable_path = self.playable_path(&offer.id);
        let partial_path = self.partial_path(&offer.id);
        if playable.is_some_and(|r| r.sha256 == offer.sha256 && r.bytes == offer.bytes) && file_len(&playable_path) == Some(offer.bytes) {
            // Whatever was arriving for this meeting is an older version than the one held.
            let _ = std::fs::remove_file(&partial_path);
            lock(db)?.forget_recording(&offer.id, Some(false))?;
            return Ok(Ready::Done);
        }
        if arriving.is_some_and(|r| r.sha256 == offer.sha256 && r.bytes == offer.bytes) {
            match file_len(&partial_path) {
                Some(len) if len < offer.bytes => return Ok(Ready::From(len)),
                Some(len) if len == offer.bytes => {
                    // Every byte arrived and the session ended before the file was checked.
                    return Ok(match self.finish(db, offer, now)? {
                        None => Ready::Done,
                        Some(_) => self.begin(db, offer, sender, now)?,
                    });
                }
                // The file was renamed into place and zone stopped before writing that down.
                None if file_len(&playable_path) == Some(offer.bytes) && hash_file(&playable_path).ok().as_deref() == Some(offer.sha256.as_str()) => {
                    lock(db)?.finish_recording(&offer.id, now)?;
                    return Ok(Ready::Done);
                }
                _ => {}
            }
        }
        self.begin(db, offer, sender, now)
    }

    /// A piece of a recording that arrives with its own offer and nobody to answer: a flash
    /// goes one way, so the phone cannot be told where the file stands. The piece is kept when
    /// it starts where the file ends, or overlaps that place (the part already here is skipped,
    /// and the whole file's hash still decides at the end). A piece that starts further on is
    /// refused as `offset`: an earlier piece never arrived.
    pub fn take_piece(&self, db: &Mutex<Db>, offer: &Offer, sender: Sender<'_>, offset: u64, data: &[u8], now: f64) -> Result<Kept> {
        let have = match self.offer(db, offer, sender, now)? {
            Ready::Done => return Ok(Kept::Whole),
            Ready::Refused(why) => return Ok(Kept::Refused(why)),
            Ready::From(have) => have,
        };
        let Some(end) = offset.checked_add(data.len() as u64) else { return Ok(Kept::Refused(Refusal::BadChunk)) };
        if data.is_empty() || end > offer.bytes {
            return Ok(Kept::Refused(if data.is_empty() { Refusal::BadChunk } else { Refusal::TooLarge }));
        }
        if offset > have {
            return Ok(Kept::Refused(Refusal::Offset));
        }
        if end <= have {
            // Every byte of this piece is here already.
            return Ok(Kept::Part(have));
        }
        let mut at = have;
        for slice in data[(have - offset) as usize..].chunks(MAX_CHUNK) {
            match self.chunk(db, &offer.id, &offer.sha256, at, slice, now)? {
                Stored::Next(next) => at = next,
                Stored::Done => return Ok(Kept::Whole),
                Stored::Refused { why, .. } => return Ok(Kept::Refused(why)),
            }
        }
        Ok(Kept::Part(at))
    }

    /// Starts a recording from nothing, in place of whatever was arriving for this meeting.
    fn begin(&self, db: &Mutex<Db>, offer: &Offer, sender: Sender<'_>, now: f64) -> Result<Ready> {
        let path = self.partial_path(&offer.id);
        let _ = std::fs::remove_file(&path);
        private_file(&path, true)?;
        lock(db)?.begin_recording(&Recording {
            id: offer.id.clone(),
            complete: false,
            sha256: offer.sha256.clone(),
            bytes: offer.bytes,
            mime: MIME.to_string(),
            duration_s: offer.duration_s,
            device_id: sender.device_id.map(str::to_string),
            carrier: sender.carrier.to_string(),
            started_at: now,
            updated_at: now,
        })?;
        Ok(Ready::From(0))
    }

    /// One piece of a recording that was offered. `sha256` is the hash it was offered under,
    /// so a piece of an older version of the file is never added to a newer one.
    pub fn chunk(&self, db: &Mutex<Db>, id: &str, sha256: &str, offset: u64, data: &[u8], now: f64) -> Result<Stored> {
        let refused = |why, offset| Ok(Stored::Refused { why, offset });
        if !is_item_id(id) {
            return refused(Refusal::NoOffer, 0);
        }
        let _gate = self.gate();
        let (owner, arriving) = {
            let db = lock(db)?;
            (db.recording_owner(id)?, db.recording(id, false)?)
        };
        let Some(arriving) = arriving.filter(|r| r.sha256 == sha256) else { return refused(Refusal::NoOffer, 0) };
        let path = self.partial_path(id);
        if !matches!(owner, RecordingOwner::Live { .. }) {
            // The meeting was deleted or removed while its recording was on the way.
            let _ = std::fs::remove_file(&path);
            lock(db)?.forget_recording(id, Some(false))?;
            return refused(if owner == RecordingOwner::Removed { Refusal::Removed } else { Refusal::UnknownItem }, 0);
        }
        let Some(have) = file_len(&path) else { return refused(Refusal::NoOffer, 0) };
        if data.is_empty() || data.len() > HARD_CHUNK {
            return refused(Refusal::BadChunk, have);
        }
        if offset != have {
            return refused(Refusal::Offset, have);
        }
        if have + data.len() as u64 > arriving.bytes {
            return refused(Refusal::TooLarge, have);
        }
        {
            let mut file = private_file(&path, false)?;
            file.seek(SeekFrom::End(0))?;
            file.write_all(data).with_context(|| format!("cannot write {}", path.display()))?;
        }
        let next = have + data.len() as u64;
        if next < arriving.bytes {
            lock(db)?.touch_recording(id, now)?;
            return Ok(Stored::Next(next));
        }
        let offer = Offer { id: id.to_string(), bytes: arriving.bytes, sha256: arriving.sha256, duration_s: arriving.duration_s };
        Ok(match self.finish(db, &offer, now)? {
            None => Stored::Done,
            Some(why) => Stored::Refused { why, offset: 0 },
        })
    }

    /// Checks the whole partial file and makes it the playable one. `None` is success. A file
    /// that fails is thrown away with its row, and the reason returned.
    fn finish(&self, db: &Mutex<Db>, offer: &Offer, now: f64) -> Result<Option<Refusal>> {
        let partial = self.partial_path(&offer.id);
        let failure = if hash_file(&partial)? != offer.sha256 {
            Some(Refusal::Hash)
        } else if !looks_like_mp4(&partial)? {
            Some(Refusal::NotAudio)
        } else {
            None
        };
        if failure.is_some() {
            let _ = std::fs::remove_file(&partial);
            lock(db)?.forget_recording(&offer.id, Some(false))?;
            return Ok(failure);
        }
        // On disk before it is called playable, and before the phone is told it arrived.
        File::open(&partial)?.sync_all().ok();
        let playable = self.playable_path(&offer.id);
        std::fs::rename(&partial, &playable).with_context(|| format!("cannot write {}", playable.display()))?;
        sync_dir(&self.dir);
        lock(db)?.finish_recording(&offer.id, now)?;
        Ok(None)
    }

    /// The playable recording of a meeting that is in the library, opened. `None` when there
    /// is none, when the meeting is deleted or removed, and when the file is not the one the
    /// row describes.
    pub fn playable(&self, db: &Mutex<Db>, id: &str) -> Result<Option<Playable>> {
        if !is_item_id(id) {
            return Ok(None);
        }
        let recording = {
            let db = lock(db)?;
            if !matches!(db.recording_owner(id)?, RecordingOwner::Live { .. }) {
                return Ok(None);
            }
            db.recording(id, true)?
        };
        let Some(recording) = recording else { return Ok(None) };
        let Ok(file) = File::open(self.playable_path(id)) else { return Ok(None) };
        if file.metadata().map(|m| m.len()).ok() != Some(recording.bytes) {
            return Ok(None);
        }
        Ok(Some(Playable { file, recording }))
    }

    /// What the page shows about a meeting's recording: the playable one, and how far one
    /// that is arriving has come.
    pub fn about(&self, db: &Db, id: &str) -> Result<Option<Value>> {
        if !is_item_id(id) {
            return Ok(None);
        }
        let playable = db.recording(id, true)?.filter(|r| file_len(&self.playable_path(id)) == Some(r.bytes));
        let arriving = db.recording(id, false)?;
        if playable.is_none() && arriving.is_none() {
            return Ok(None);
        }
        let mut about = serde_json::Map::new();
        if let Some(recording) = playable {
            about.insert("bytes".into(), json!(recording.bytes));
            about.insert("duration_s".into(), json!(recording.duration_s));
            about.insert("received_at".into(), json!(recording.updated_at));
            // Changes when the recording does, so the page never plays a stale copy.
            about.insert("version".into(), json!(&recording.sha256[..16]));
        }
        if let Some(recording) = arriving {
            let have = file_len(&self.partial_path(id)).unwrap_or(0).min(recording.bytes);
            about.insert("arriving".into(), json!({ "bytes": recording.bytes, "received": have }));
        }
        Ok(Some(Value::Object(about)))
    }

    /// Removes what may no longer be kept: recordings of meetings that were deleted on the
    /// phone or erased here, recordings that stopped arriving [`STALE_SECONDS`] ago, and any
    /// file in the folder that no row accounts for. A meeting the person removed on the page
    /// keeps its recording, unplayed, for as long as its words can be put back.
    pub fn sweep(&self, db: &Mutex<Db>, now: f64) -> Result<Swept> {
        let _gate = self.gate();
        let mut swept = Swept::default();
        let mut keep = std::collections::BTreeSet::new();
        {
            let db = lock(db)?;
            for recording in db.recordings()? {
                let owner = db.recording_owner(&recording.id)?;
                let stale = !recording.complete && now - recording.updated_at > STALE_SECONDS;
                // Only a plain id was ever written as a file name. A row with any other id was
                // not written by this code and is not followed to a path.
                let named = is_item_id(&recording.id);
                if owner == RecordingOwner::Gone || stale || !named {
                    db.forget_recording(&recording.id, Some(recording.complete))?;
                    if recording.complete {
                        swept.recordings += 1;
                    } else {
                        swept.partial += 1;
                    }
                    continue;
                }
                keep.insert(if recording.complete { format!("{}.m4a", recording.id) } else { format!("{}.part", recording.id) });
            }
        }
        // Rows first, files after: a file whose row is gone is never served, so stopping
        // between the two leaves nothing playable, and the next sweep finds the file.
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(swept),
            Err(e) => return Err(e).with_context(|| format!("cannot read {}", self.dir.display())),
        };
        let counted = swept.recordings + swept.partial;
        let mut removed = 0usize;
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if keep.contains(&name) {
                continue;
            }
            let path = entry.path();
            let gone = if entry.file_type().is_ok_and(|t| t.is_dir()) { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
            if gone.is_ok() {
                removed += 1;
            }
        }
        swept.stray = removed.saturating_sub(counted);
        Ok(swept)
    }
}

fn lock(db: &Mutex<Db>) -> Result<MutexGuard<'_, Db>> {
    db.lock().map_err(|_| anyhow!("the library is unavailable"))
}

/// Whether a sender may write to a meeting. The phone a meeting came from is the only one
/// that may send its recording. When either side is unknown (an old row, a phone that sent no
/// id) the pairing itself is the check, as it is for the meeting's words.
fn same_phone(owner: Option<&str>, sender: Option<&str>) -> bool {
    match (owner, sender) {
        (Some(owner), Some(sender)) => bare_phone_id(owner).eq_ignore_ascii_case(bare_phone_id(sender)),
        _ => true,
    }
}

/// A phone's install id without the mark of the carrier it was first seen on.
fn bare_phone_id(id: &str) -> &str {
    id.strip_prefix(crate::db::FLASH_DEVICE_PREFIX).unwrap_or(id)
}

/// True for an item id that is safe as a file name: a UUID as the library stores ids, 36
/// characters of uppercase hex with hyphens at the usual places. Nothing else is accepted, so
/// no id can hold a separator, a dot, a drive letter or a device name.
pub fn is_item_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    bytes.len() == 36
        && bytes.iter().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => *b == b'-',
            _ => matches!(b, b'0'..=b'9' | b'A'..=b'F'),
        })
}

/// True for 64 lowercase hex digits.
pub fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn file_len(path: &Path) -> Option<u64> {
    std::fs::symlink_metadata(path).ok().filter(|m| m.is_file()).map(|m| m.len())
}

/// Opens a file only its owner can read, for writing. `fresh` empties it.
fn private_file(path: &Path, fresh: bool) -> Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(fresh).truncate(fresh);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // Never through a link someone put where the file should be.
        options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    let file = options.open(path).with_context(|| format!("cannot write {}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
    }
    Ok(file)
}

/// Lowercase hex SHA-256 of a whole file, read from disk.
pub fn hash_file(path: &Path) -> Result<String> {
    let mut file = File::open(path).with_context(|| format!("cannot read {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(paths::hex(&hasher.finalize()))
}

/// True when the file starts as an MPEG-4 file does: a first box named `ftyp`. This is not a
/// check that the audio is sound, only that a browser is handed the kind of file it was told.
fn looks_like_mp4(path: &Path) -> Result<bool> {
    let mut head = [0u8; 12];
    let mut file = File::open(path)?;
    let mut read = 0;
    while read < head.len() {
        match file.read(&mut head[read..])? {
            0 => return Ok(false),
            n => read += n,
        }
    }
    Ok(&head[4..8] == b"ftyp")
}

/// Asks the system to write a folder's entries down, so a rename survives a power cut.
fn sync_dir(dir: &Path) {
    #[cfg(unix)]
    {
        if let Ok(handle) = File::open(dir) {
            let _ = handle.sync_all();
        }
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
    }
}

/// Reads standard base64 with its padding, as RFC 4648 section 4 writes it. Strict: no line
/// breaks, no other alphabet, no missing padding, no stray bits after the last byte.
pub fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let value = |b: u8| -> Option<u32> {
        Some(match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    let groups = bytes.len() / 4;
    for (index, group) in bytes.as_chunks::<4>().0.iter().enumerate() {
        let pad = group.iter().rev().take_while(|b| **b == b'=').count();
        if pad > 2 || (pad > 0 && index + 1 != groups) {
            return None;
        }
        let mut word = 0u32;
        for b in &group[..4 - pad] {
            word = (word << 6) | value(*b)?;
        }
        word <<= 6 * pad as u32;
        // The bits a padded group leaves over must be zero, so each text is one file.
        if (pad == 1 && word & 0xff != 0) || (pad == 2 && word & 0xffff != 0) {
            return None;
        }
        out.push((word >> 16) as u8);
        if pad < 2 {
            out.push((word >> 8) as u8);
        }
        if pad < 1 {
            out.push(word as u8);
        }
    }
    Some(out)
}

/// Writes bytes as standard base64 with padding.
pub fn encode_base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let word = (group[0] as u32) << 16 | (*group.get(1).unwrap_or(&0) as u32) << 8 | *group.get(2).unwrap_or(&0) as u32;
        out.push(DIGITS[(word >> 18) as usize & 63] as char);
        out.push(DIGITS[(word >> 12) as usize & 63] as char);
        out.push(if group.len() > 1 { DIGITS[(word >> 6) as usize & 63] as char } else { '=' });
        out.push(if group.len() > 2 { DIGITS[word as usize & 63] as char } else { '=' });
    }
    out
}

/// Reads an offer out of a message from a phone: `id`, `bytes`, `sha256`, `mime` and
/// optionally `duration_s`. `None` when it cannot be an offer this computer keeps.
pub fn offer_from_json(value: &Value) -> Option<Offer> {
    let id = value.get("id")?.as_str()?.trim().to_ascii_uppercase();
    let bytes = value.get("bytes")?.as_u64()?;
    let sha256 = value.get("sha256")?.as_str()?.trim().to_ascii_lowercase();
    if value.get("mime").and_then(Value::as_str) != Some(MIME) {
        return None;
    }
    let duration_s = match value.get("duration_s") {
        None | Some(Value::Null) => None,
        Some(other) => Some(other.as_f64()?),
    };
    Some(Offer { id, bytes, sha256, duration_s })
}

/// The bytes of a small, valid-looking MPEG-4 file of a chosen size, for tests: an `ftyp`
/// box and filler that differs with `seed`.
#[cfg(test)]
pub fn sample_file(bytes: usize, seed: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.max(12));
    out.extend_from_slice(&[0, 0, 0, 12]);
    out.extend_from_slice(b"ftypM4A ");
    let mut state = 0x9e37_79b9u32 ^ seed as u32;
    while out.len() < bytes {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        out.push((state >> 24) as u8);
    }
    out
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    paths::hex(&Sha256::digest(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Delivery;
    use crate::item::{Carrier, Item};

    const MEETING: &str = "9F1C2E6A-0000-4000-8000-000000000001";
    const OTHER: &str = "9F1C2E6A-0000-4000-8000-000000000002";
    const PHONE: &str = "5B1E7C10-AAAA-4BBB-8CCC-000000000001";

    struct Fixture {
        _dir: TempDir,
        root: PathBuf,
        store: Arc<AudioStore>,
        db: Mutex<Db>,
    }

    /// A directory that is removed when the test ends.
    struct TempDir(PathBuf);

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn fixture() -> Fixture {
        let root = std::env::temp_dir().join(format!("zone-audio-test-{}", paths::new_uuid()));
        std::fs::create_dir_all(&root).unwrap();
        let store = AudioStore::open(&root).unwrap();
        let db = Mutex::new(Db::open_in_memory().unwrap());
        Fixture { _dir: TempDir(root.clone()), root, store, db }
    }

    fn meeting(id: &str, updated_at: f64, deleted: bool) -> Item {
        Item::from_json(&if deleted {
            json!({ "id": id, "kind": "meeting", "deleted": true, "updated_at": updated_at })
        } else {
            json!({ "id": id, "kind": "meeting", "created_at": 100.0, "updated_at": updated_at, "text": "Ana: hello", "title": "Sync" })
        })
        .unwrap()
    }

    fn deliver(fixture: &Fixture, items: &[Item], device: Option<&str>) {
        let delivery = Delivery { carrier: Carrier::Link, device_id: device, received_at: 200.0 };
        fixture.db.lock().unwrap().apply_items(items, &delivery).unwrap();
    }

    fn sender(device: Option<&str>) -> Sender<'_> {
        Sender { device_id: device, carrier: "link" }
    }

    fn offer_for(id: &str, file: &[u8]) -> Offer {
        Offer { id: id.to_string(), bytes: file.len() as u64, sha256: sha256_hex(file), duration_s: Some(12.5) }
    }

    /// Sends a whole file in pieces and returns the last answer.
    fn send(fixture: &Fixture, id: &str, file: &[u8], from: u64, piece: usize) -> Stored {
        let sha = sha256_hex(file);
        let mut offset = from as usize;
        loop {
            let end = (offset + piece).min(file.len());
            match fixture.store.chunk(&fixture.db, id, &sha, offset as u64, &file[offset..end], 300.0).unwrap() {
                Stored::Next(next) => offset = next as usize,
                other => return other,
            }
        }
    }

    #[test]
    fn base64_round_trips_and_is_strict() {
        for len in 0..40usize {
            let bytes: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
            let text = encode_base64(&bytes);
            assert_eq!(decode_base64(&text).unwrap(), bytes, "length {len}");
        }
        assert_eq!(encode_base64(b"any carnal pleas"), "YW55IGNhcm5hbCBwbGVhcw==");
        assert_eq!(decode_base64("YW55IGNhcm5hbCBwbGVhc3U=").unwrap(), b"any carnal pleasu");
        // Missing padding, the URL alphabet, a line break, padding in the middle, spare bits.
        for bad in ["YW55", "YW5", "YW55IGNhcm5hbCBwbGVhcw", "-_-_", "YW55\nYW55", "YW==YW55", "YW5=YW55", "YR==", "YW5", "=AAA", "A===", "YW5/="] {
            if bad == "YW55" {
                assert!(decode_base64(bad).is_some());
            } else {
                assert!(decode_base64(bad).is_none(), "{bad:?} was read");
            }
        }
    }

    #[test]
    fn only_a_plain_uuid_is_a_file_name() {
        assert!(is_item_id(MEETING));
        for bad in [
            "",
            "A",
            "../../../../etc/passwd",
            "9f1c2e6a-0000-4000-8000-000000000001",
            "9F1C2E6A-0000-4000-8000-00000000000",
            "9F1C2E6A-0000-4000-8000-0000000000011",
            "9F1C2E6A/0000-4000-8000-000000000001",
            "9F1C2E6A-0000-4000-8000-00000000000.",
            "..\\..\\..\\..\\Windows\\System32\\con",
            "9F1C2E6A-0000-4000-8000-00000000000\0",
            "9F1C2E6A-0000-4000-8000-00000000000G",
        ] {
            assert!(!is_item_id(bad), "{bad:?} was accepted");
        }
    }

    #[test]
    fn a_recording_arrives_in_pieces_and_plays_only_when_whole() {
        let f = fixture();
        deliver(&f, &[meeting(MEETING, 150.0, false)], Some(PHONE));
        let file = sample_file(100_000, 1);
        assert_eq!(f.store.offer(&f.db, &offer_for(MEETING, &file), sender(Some(PHONE)), 300.0).unwrap(), Ready::From(0));
        let sha = sha256_hex(&file);
        assert_eq!(f.store.chunk(&f.db, MEETING, &sha, 0, &file[..40_000], 300.0).unwrap(), Stored::Next(40_000));
        // Half a file is never playable, and the page is told it is arriving.
        assert!(f.store.playable(&f.db, MEETING).unwrap().is_none());
        let about = f.store.about(&f.db.lock().unwrap(), MEETING).unwrap().unwrap();
        assert_eq!(about["arriving"], json!({ "bytes": 100_000, "received": 40_000 }));
        assert!(about.get("version").is_none());
        let (held, partial) = f.store.held(&f.db, Some(PHONE)).unwrap();
        assert!(held.is_empty());
        assert_eq!(partial[MEETING], json!({ "sha256": sha, "bytes": 100_000, "offset": 40_000 }));

        assert_eq!(send(&f, MEETING, &file, 40_000, 25_000), Stored::Done);
        let mut playable = f.store.playable(&f.db, MEETING).unwrap().unwrap();
        let mut stored = Vec::new();
        playable.file.read_to_end(&mut stored).unwrap();
        assert_eq!(stored, file);
        assert_eq!(playable.recording.sha256, sha);
        assert_eq!(playable.recording.duration_s, Some(12.5));
        let (held, partial) = f.store.held(&f.db, Some(PHONE)).unwrap();
        assert_eq!(held[MEETING], sha);
        assert!(partial.is_empty());
        assert!(!f.root.join("audio").join(format!("{MEETING}.part")).exists());
        // Offered again, nothing is sent again.
        assert_eq!(f.store.offer(&f.db, &offer_for(MEETING, &file), sender(Some(PHONE)), 301.0).unwrap(), Ready::Done);
    }

    #[cfg(unix)]
    #[test]
    fn files_and_folder_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let f = fixture();
        deliver(&f, &[meeting(MEETING, 150.0, false)], Some(PHONE));
        let file = sample_file(5_000, 2);
        f.store.offer(&f.db, &offer_for(MEETING, &file), sender(Some(PHONE)), 300.0).unwrap();
        let dir = f.root.join("audio");
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&dir.join(format!("{MEETING}.part"))), 0o600);
        assert_eq!(send(&f, MEETING, &file, 0, 1_000), Stored::Done);
        assert_eq!(mode(&dir.join(format!("{MEETING}.m4a"))), 0o600);
    }

    #[test]
    fn a_cut_transfer_resumes_where_it_stopped() {
        let f = fixture();
        deliver(&f, &[meeting(MEETING, 150.0, false)], Some(PHONE));
        let file = sample_file(300_000, 3);
        let offer = offer_for(MEETING, &file);
        assert_eq!(f.store.offer(&f.db, &offer, sender(Some(PHONE)), 300.0).unwrap(), Ready::From(0));
        f.store.chunk(&f.db, MEETING, &offer.sha256, 0, &file[..120_000], 300.0).unwrap();
        // The connection drops here. A new session offers the same file.
        assert_eq!(f.store.offer(&f.db, &offer, sender(Some(PHONE)), 400.0).unwrap(), Ready::From(120_000));
        assert_eq!(send(&f, MEETING, &file, 120_000, 64_000), Stored::Done);
        assert_eq!(hash_file(&f.root.join("audio").join(format!("{MEETING}.m4a"))).unwrap(), offer.sha256);
    }

    #[test]
    fn flash_accepts_overlap_but_never_a_gap_or_another_phone() {
        let f = fixture();
        deliver(&f, &[meeting(MEETING, 150.0, false)], Some(PHONE));
        let file = sample_file(300_000, 3);
        let offer = offer_for(MEETING, &file);
        let take = |offset: usize, end: usize| {
            f.store.take_piece(&f.db, &offer, sender(Some(PHONE)), offset as u64, &file[offset..end], 300.0).unwrap()
        };
        assert!(matches!(f.store.take_piece(&f.db, &offer, sender(Some("other")), 0, &file[..8], 300.0).unwrap(), Kept::Refused(_)));
        assert_eq!(take(0, 120_000), Kept::Part(120_000));
        assert_eq!(take(0, 120_000), Kept::Part(120_000));
        assert_eq!(take(190_000, file.len()), Kept::Refused(Refusal::Offset));
        assert_eq!(take(110_000, file.len()), Kept::Whole);
        assert_eq!(take(110_000, file.len()), Kept::Whole);
        assert_eq!(hash_file(&f.root.join("audio").join(format!("{MEETING}.m4a"))).unwrap(), offer.sha256);
    }

    #[test]
    fn a_new_version_replaces_the_old_one_only_when_whole() {
        let f = fixture();
        deliver(&f, &[meeting(MEETING, 150.0, false)], Some(PHONE));
        let first = sample_file(50_000, 4);
        f.store.offer(&f.db, &offer_for(MEETING, &first), sender(Some(PHONE)), 300.0).unwrap();
        assert_eq!(send(&f, MEETING, &first, 0, 20_000), Stored::Done);
        // The meeting was merged on the phone, so its audio is a new file.
        let second = sample_file(80_000, 5);
        assert_eq!(f.store.offer(&f.db, &offer_for(MEETING, &second), sender(Some(PHONE)), 310.0).unwrap(), Ready::From(0));
        f.store.chunk(&f.db, MEETING, &sha256_hex(&second), 0, &second[..30_000], 310.0).unwrap();
        // The old one still plays while the new one arrives.
        assert_eq!(f.store.playable(&f.db, MEETING).unwrap().unwrap().recording.sha256, sha256_hex(&first));
        // A piece of the old file is not added to the new one.
        assert_eq!(
            f.store.chunk(&f.db, MEETING, &sha256_hex(&first), 30_000, &first[30_000..], 311.0).unwrap(),
            Stored::Refused { why: Refusal::NoOffer, offset: 0 }
        );
        assert_eq!(send(&f, MEETING, &second, 30_000, 30_000), Stored::Done);
        assert_eq!(f.store.playable(&f.db, MEETING).unwrap().unwrap().recording.sha256, sha256_hex(&second));
        assert_eq!(f.db.lock().unwrap().recordings().unwrap().len(), 1);
    }

    #[test]
    fn sizes_offsets_and_offers_are_bounded() {
        let f = fixture();
        deliver(&f, &[meeting(MEETING, 150.0, false)], Some(PHONE));
        let file = sample_file(10_000, 6);
        let good = offer_for(MEETING, &file);
        let refused = |offer: &Offer| f.store.offer(&f.db, offer, sender(Some(PHONE)), 300.0).unwrap();
        assert_eq!(refused(&Offer { bytes: MAX_BYTES + 1, ..good.clone() }), Ready::Refused(Refusal::TooLarge));
        assert_eq!(refused(&Offer { bytes: 0, ..good.clone() }), Ready::Refused(Refusal::BadOffer));
        assert_eq!(refused(&Offer { sha256: "abc".into(), ..good.clone() }), Ready::Refused(Refusal::BadOffer));
        assert_eq!(refused(&Offer { sha256: good.sha256.to_uppercase(), ..good.clone() }), Ready::Refused(Refusal::BadOffer));
        assert_eq!(refused(&Offer { duration_s: Some(f64::NAN), ..good.clone() }), Ready::Refused(Refusal::BadOffer));
        assert_eq!(refused(&Offer { id: "../../etc/passwd".into(), ..good.clone() }), Ready::Refused(Refusal::BadOffer));
        // No meeting with that id, and a note is not a meeting.
        assert_eq!(refused(&Offer { id: OTHER.into(), ..good.clone() }), Ready::Refused(Refusal::UnknownItem));
        let note = Item::from_json(&json!({ "id": OTHER, "kind": "note", "created_at": 1.0, "updated_at": 2.0, "text": "x" })).unwrap();
        deliver(&f, &[note], Some(PHONE));
        assert_eq!(refused(&Offer { id: OTHER.into(), ..good.clone() }), Ready::Refused(Refusal::UnknownItem));
        // Nothing was written for any of them.
        assert_eq!(std::fs::read_dir(f.root.join("audio")).unwrap().count(), 0);

        assert_eq!(refused(&good), Ready::From(0));
        let piece = |offset: u64, data: &[u8]| f.store.chunk(&f.db, MEETING, &good.sha256, offset, data, 300.0).unwrap();
        assert_eq!(piece(0, &[]), Stored::Refused { why: Refusal::BadChunk, offset: 0 });
        assert_eq!(piece(0, &vec![0u8; HARD_CHUNK + 1]), Stored::Refused { why: Refusal::BadChunk, offset: 0 });
        assert_eq!(piece(5, &file[5..10]), Stored::Refused { why: Refusal::Offset, offset: 0 });
        assert_eq!(piece(0, &file[..4_000]), Stored::Next(4_000));
        // The same piece again, a gap, and a piece that runs past the size offered.
        assert_eq!(piece(0, &file[..4_000]), Stored::Refused { why: Refusal::Offset, offset: 4_000 });
        assert_eq!(piece(6_000, &file[6_000..]), Stored::Refused { why: Refusal::Offset, offset: 4_000 });
        assert_eq!(piece(4_000, &vec![1u8; 6_001]), Stored::Refused { why: Refusal::TooLarge, offset: 4_000 });
        assert_eq!(std::fs::metadata(f.root.join("audio").join(format!("{MEETING}.part"))).unwrap().len(), 4_000);
        // A piece for a meeting never offered.
        assert_eq!(f.store.chunk(&f.db, OTHER, &good.sha256, 0, &file, 300.0).unwrap(), Stored::Refused { why: Refusal::NoOffer, offset: 0 });
        assert_eq!(f.store.chunk(&f.db, "../x", &good.sha256, 0, &file, 300.0).unwrap(), Stored::Refused { why: Refusal::NoOffer, offset: 0 });
    }

    #[test]
    fn a_file_with_the_wrong_hash_never_plays_and_leaves_nothing() {
        let f = fixture();
        deliver(&f, &[meeting(MEETING, 150.0, false)], Some(PHONE));
        let file = sample_file(20_000, 7);
        let offer = offer_for(MEETING, &file);
        f.store.offer(&f.db, &offer, sender(Some(PHONE)), 300.0).unwrap();
        let mut wrong = file.clone();
        wrong[15_000] ^= 1;
        assert_eq!(f.store.chunk(&f.db, MEETING, &offer.sha256, 0, &wrong, 300.0).unwrap(), Stored::Refused { why: Refusal::Hash, offset: 0 });
        assert!(f.store.playable(&f.db, MEETING).unwrap().is_none());
        assert_eq!(std::fs::read_dir(f.root.join("audio")).unwrap().count(), 0);
        assert!(f.db.lock().unwrap().recordings().unwrap().is_empty());
        // The phone starts over and this time it arrives whole.
        assert_eq!(f.store.offer(&f.db, &offer, sender(Some(PHONE)), 301.0).unwrap(), Ready::From(0));
        assert_eq!(send(&f, MEETING, &file, 0, 8_000), Stored::Done);
    }

    #[test]
    fn a_file_that_is_not_mpeg4_never_plays() {
        let f = fixture();
        deliver(&f, &[meeting(MEETING, 150.0, false)], Some(PHONE));
        let file = b"<html><script>alert(1)</script></html>".to_vec();
        let offer = offer_for(MEETING, &file);
        f.store.offer(&f.db, &offer, sender(Some(PHONE)), 300.0).unwrap();
        assert_eq!(f.store.chunk(&f.db, MEETING, &offer.sha256, 0, &file, 300.0).unwrap(), Stored::Refused { why: Refusal::NotAudio, offset: 0 });
        assert!(f.store.playable(&f.db, MEETING).unwrap().is_none());
        assert_eq!(std::fs::read_dir(f.root.join("audio")).unwrap().count(), 0);
    }

    #[test]
    fn only_the_meetings_own_phone_may_send_its_recording() {
        let f = fixture();
        deliver(&f, &[meeting(MEETING, 150.0, false)], Some(PHONE));
        let file = sample_file(1_000, 8);
        let offer = offer_for(MEETING, &file);
        let other_phone = "5B1E7C10-AAAA-4BBB-8CCC-000000000002";
        assert_eq!(f.store.offer(&f.db, &offer, sender(Some(other_phone)), 300.0).unwrap(), Ready::Refused(Refusal::UnknownItem));
        // The same phone over Flash, whose row id carries a prefix.
        let flash_id = crate::db::flash_device_id(PHONE);
        assert_eq!(f.store.offer(&f.db, &offer, Sender { device_id: Some(&flash_id), carrier: "flash" }, 300.0).unwrap(), Ready::From(0));
        assert_eq!(send(&f, MEETING, &file, 0, 1_000), Stored::Done);
        // What one phone is told it holds does not list another phone's recordings.
        assert!(f.store.held(&f.db, Some(other_phone)).unwrap().0.is_empty());
        assert_eq!(f.store.held(&f.db, Some(PHONE)).unwrap().0.len(), 1);
    }

    #[test]
    fn deleting_the_meeting_on_the_phone_removes_its_recording() {
        let f = fixture();
        deliver(&f, &[meeting(MEETING, 150.0, false), meeting(OTHER, 150.0, false)], Some(PHONE));
        let file = sample_file(9_000, 9);
        for id in [MEETING, OTHER] {
            f.store.offer(&f.db, &offer_for(id, &file), sender(Some(PHONE)), 300.0).unwrap();
            assert_eq!(send(&f, id, &file, 0, 4_000), Stored::Done);
        }
        // Nothing to clear while both meetings are here.
        assert_eq!(f.store.sweep(&f.db, 400.0).unwrap(), Swept::default());
        deliver(&f, &[meeting(MEETING, 500.0, true)], Some(PHONE));
        // Not served from the moment the meeting is deleted, before any sweep.
        assert!(f.store.playable(&f.db, MEETING).unwrap().is_none());
        assert_eq!(f.store.sweep(&f.db, 501.0).unwrap(), Swept { recordings: 1, partial: 0, stray: 0 });
        assert!(!f.root.join("audio").join(format!("{MEETING}.m4a")).exists());
        assert!(f.root.join("audio").join(format!("{OTHER}.m4a")).exists());
        assert!(f.store.playable(&f.db, OTHER).unwrap().is_some());
        // And it cannot be sent again for a meeting that is gone.
        assert_eq!(f.store.offer(&f.db, &offer_for(MEETING, &file), sender(Some(PHONE)), 502.0).unwrap(), Ready::Refused(Refusal::UnknownItem));
    }

    #[test]
    fn a_meeting_the_phone_no_longer_lists_loses_its_recording() {
        let f = fixture();
        deliver(&f, &[meeting(MEETING, 150.0, false), meeting(OTHER, 150.0, false)], Some(PHONE));
        let file = sample_file(9_000, 10);
        f.store.offer(&f.db, &offer_for(MEETING, &file), sender(Some(PHONE)), 300.0).unwrap();
        assert_eq!(send(&f, MEETING, &file, 0, 9_000), Stored::Done);
        // The phone's reconcile lists every live meeting. This one is not among them.
        let kinds = BTreeMap::from([("meeting".to_string(), vec![OTHER.to_string()])]);
        assert_eq!(f.db.lock().unwrap().reconcile_live_ids(Some(PHONE), &kinds, 600.0).unwrap(), 1);
        assert_eq!(f.store.sweep(&f.db, 601.0).unwrap().recordings, 1);
        assert_eq!(std::fs::read_dir(f.root.join("audio")).unwrap().count(), 0);
    }

    #[test]
    fn a_meeting_removed_on_the_page_keeps_its_recording_until_its_words_are_erased() {
        let f = fixture();
        deliver(&f, &[meeting(MEETING, 150.0, false)], Some(PHONE));
        let file = sample_file(9_000, 11);
        let offer = offer_for(MEETING, &file);
        f.store.offer(&f.db, &offer, sender(Some(PHONE)), 300.0).unwrap();
        assert_eq!(send(&f, MEETING, &file, 0, 9_000), Stored::Done);
        let removed_at = 1_000.0;
        f.db.lock().unwrap().remove_items(&[MEETING.to_string()], removed_at).unwrap();
        // Kept, and not played.
        assert!(f.store.playable(&f.db, MEETING).unwrap().is_none());
        assert_eq!(f.store.sweep(&f.db, removed_at + 1.0).unwrap(), Swept::default());
        assert!(f.root.join("audio").join(format!("{MEETING}.m4a")).exists());
        // Not accepted again while removed.
        assert_eq!(f.store.offer(&f.db, &offer, sender(Some(PHONE)), removed_at + 2.0).unwrap(), Ready::Refused(Refusal::Removed));
        // Put back, it plays again.
        f.db.lock().unwrap().restore_items(&[MEETING.to_string()]).unwrap();
        assert!(f.store.playable(&f.db, MEETING).unwrap().is_some());
        // Removed again and left until the words are erased: the recording goes with them.
        f.db.lock().unwrap().remove_items(&[MEETING.to_string()], removed_at).unwrap();
        let later = removed_at + crate::db::REMOVED_KEPT_SECONDS + 1.0;
        assert_eq!(f.db.lock().unwrap().erase_old_removed(later).unwrap(), 1);
        assert_eq!(f.store.sweep(&f.db, later).unwrap().recordings, 1);
        assert_eq!(std::fs::read_dir(f.root.join("audio")).unwrap().count(), 0);
    }

    #[test]
    fn a_meeting_removed_on_the_page_then_deleted_on_the_phone_loses_its_recording() {
        let f = fixture();
        deliver(&f, &[meeting(MEETING, 150.0, false)], Some(PHONE));
        let file = sample_file(9_000, 12);
        f.store.offer(&f.db, &offer_for(MEETING, &file), sender(Some(PHONE)), 300.0).unwrap();
        assert_eq!(send(&f, MEETING, &file, 0, 9_000), Stored::Done);
        f.db.lock().unwrap().remove_items(&[MEETING.to_string()], 1_000.0).unwrap();
        deliver(&f, &[meeting(MEETING, 2_000.0, true)], Some(PHONE));
        assert_eq!(f.store.sweep(&f.db, 2_001.0).unwrap().recordings, 1);
        assert_eq!(std::fs::read_dir(f.root.join("audio")).unwrap().count(), 0);
    }

    #[test]
    fn the_sweep_clears_stale_partials_and_stray_files() {
        let f = fixture();
        deliver(&f, &[meeting(MEETING, 150.0, false), meeting(OTHER, 150.0, false)], Some(PHONE));
        let file = sample_file(9_000, 13);
        f.store.offer(&f.db, &offer_for(MEETING, &file), sender(Some(PHONE)), 300.0).unwrap();
        f.store.chunk(&f.db, MEETING, &sha256_hex(&file), 0, &file[..100], 300.0).unwrap();
        f.store.offer(&f.db, &offer_for(OTHER, &file), sender(Some(PHONE)), 300.0).unwrap();
        assert_eq!(send(&f, OTHER, &file, 0, 9_000), Stored::Done);
        let dir = f.root.join("audio");
        std::fs::write(dir.join("notes.txt"), b"left here by something else").unwrap();
        std::fs::write(dir.join("9F1C2E6A-0000-4000-8000-000000000003.m4a"), b"no row").unwrap();
        std::fs::create_dir(dir.join("folder")).unwrap();
        // A day later the partial is still wanted. The strays go.
        assert_eq!(f.store.sweep(&f.db, 300.0 + 86_400.0).unwrap(), Swept { recordings: 0, partial: 0, stray: 3 });
        assert!(dir.join(format!("{MEETING}.part")).exists());
        // After the limit the partial goes too, and the playable one stays.
        assert_eq!(f.store.sweep(&f.db, 301.0 + STALE_SECONDS).unwrap(), Swept { recordings: 0, partial: 1, stray: 0 });
        let left: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(left, vec![format!("{OTHER}.m4a")]);
    }

    #[test]
    fn a_piece_for_a_meeting_deleted_meanwhile_is_dropped_with_the_partial() {
        let f = fixture();
        deliver(&f, &[meeting(MEETING, 150.0, false)], Some(PHONE));
        let file = sample_file(9_000, 14);
        let offer = offer_for(MEETING, &file);
        f.store.offer(&f.db, &offer, sender(Some(PHONE)), 300.0).unwrap();
        f.store.chunk(&f.db, MEETING, &offer.sha256, 0, &file[..4_000], 300.0).unwrap();
        deliver(&f, &[meeting(MEETING, 500.0, true)], Some(PHONE));
        assert_eq!(
            f.store.chunk(&f.db, MEETING, &offer.sha256, 4_000, &file[4_000..], 501.0).unwrap(),
            Stored::Refused { why: Refusal::UnknownItem, offset: 0 }
        );
        assert_eq!(std::fs::read_dir(f.root.join("audio")).unwrap().count(), 0);
        assert!(f.db.lock().unwrap().recordings().unwrap().is_empty());
    }

    #[test]
    fn zone_stopping_between_the_rename_and_the_row_is_healed_by_the_next_offer() {
        let f = fixture();
        deliver(&f, &[meeting(MEETING, 150.0, false)], Some(PHONE));
        let file = sample_file(9_000, 15);
        let offer = offer_for(MEETING, &file);
        f.store.offer(&f.db, &offer, sender(Some(PHONE)), 300.0).unwrap();
        f.store.chunk(&f.db, MEETING, &offer.sha256, 0, &file[..8_000], 300.0).unwrap();
        // As if the last piece was written and renamed, and the row never updated.
        let dir = f.root.join("audio");
        std::fs::write(dir.join(format!("{MEETING}.part")), &file).unwrap();
        std::fs::rename(dir.join(format!("{MEETING}.part")), dir.join(format!("{MEETING}.m4a"))).unwrap();
        assert!(f.store.playable(&f.db, MEETING).unwrap().is_none());
        assert_eq!(f.store.offer(&f.db, &offer, sender(Some(PHONE)), 400.0).unwrap(), Ready::Done);
        assert!(f.store.playable(&f.db, MEETING).unwrap().is_some());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_where_the_partial_should_be_is_not_followed() {
        let f = fixture();
        deliver(&f, &[meeting(MEETING, 150.0, false)], Some(PHONE));
        let file = sample_file(2_000, 16);
        let offer = offer_for(MEETING, &file);
        f.store.offer(&f.db, &offer, sender(Some(PHONE)), 300.0).unwrap();
        let outside = f.root.join("outside.txt");
        std::fs::write(&outside, b"untouched").unwrap();
        let partial = f.root.join("audio").join(format!("{MEETING}.part"));
        std::fs::remove_file(&partial).unwrap();
        std::os::unix::fs::symlink(&outside, &partial).unwrap();
        // The link is not a file of ours: the piece has nowhere to go.
        assert_eq!(f.store.chunk(&f.db, MEETING, &offer.sha256, 0, &file, 300.0).unwrap(), Stored::Refused { why: Refusal::NoOffer, offset: 0 });
        assert_eq!(std::fs::read(&outside).unwrap(), b"untouched");
    }

    #[test]
    fn offers_are_read_strictly() {
        let good = json!({ "t": "audio_offer", "id": MEETING.to_lowercase(), "bytes": 10, "sha256": "AB".repeat(32), "mime": "audio/mp4", "duration_s": 3.5 });
        let offer = offer_from_json(&good).unwrap();
        assert_eq!(offer.id, MEETING);
        assert_eq!(offer.sha256, "ab".repeat(32));
        assert_eq!(offer.duration_s, Some(3.5));
        let without = |key: &str| {
            let mut value = good.clone();
            value.as_object_mut().unwrap().remove(key);
            value
        };
        assert!(offer_from_json(&without("id")).is_none());
        assert!(offer_from_json(&without("bytes")).is_none());
        assert!(offer_from_json(&without("sha256")).is_none());
        assert!(offer_from_json(&without("mime")).is_none());
        assert!(offer_from_json(&without("duration_s")).is_some());
        let mut other = good.clone();
        other["mime"] = json!("text/html");
        assert!(offer_from_json(&other).is_none());
        other = good.clone();
        other["bytes"] = json!(-4);
        assert!(offer_from_json(&other).is_none());
        other = good.clone();
        other["duration_s"] = json!("long");
        assert!(offer_from_json(&other).is_none());
    }
}
