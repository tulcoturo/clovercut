// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer and Concat contributors

//! Project folders on disk, and the list of recently opened ones.
//!
//! A project is a directory containing `concat.json`. That file is written the
//! moment the project is created, so a project is a real thing from the start
//! rather than a promise the app keeps only if you remember to save.
//!
//! The recents list lives in the app's config directory, not in any project.
//! It describes this machine's history, and copying a project folder to
//! another machine should not drag one person's recent files along with it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use concat_project::{DocumentSettings, from_document, to_document};
use serde::{Deserialize, Serialize};

const MANIFEST: &str = "concat.json";
/// The manifest's earlier names, newest first. Projects created before a
/// rename keep theirs forever: the manifest is read and written under the
/// name it has, and only brand-new projects get the current one. A rename
/// must never orphan an edit.
const LEGACY_MANIFESTS: &[&str] = &["wolfcut.json"];

/// The manifest file this project actually uses: the current name, a legacy
/// name if that is what exists, the current name for a fresh folder.
pub fn manifest_path(root: &Path) -> PathBuf {
    let current = root.join(MANIFEST);
    if current.is_file() {
        return current;
    }
    for legacy in LEGACY_MANIFESTS {
        let candidate = root.join(legacy);
        if candidate.is_file() {
            return candidate;
        }
    }
    current
}

/// Whether `root` holds a project: any manifest, current or legacy.
pub fn is_project(root: &Path) -> bool {
    manifest_path(root).is_file()
}

const RECENTS: &str = "recents.json";

/// Everything needed to reopen a project.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    /// The project folder.
    pub path: String,
    /// The name shown in the title bar and the recents list.
    pub name: String,
    /// Output width in pixels.
    pub width: u32,
    /// Output height in pixels.
    pub height: u32,
    /// Frame rate as an exact fraction; the decimal is never stored.
    pub rate_num: i64,
    /// Denominator of the frame rate.
    pub rate_den: i64,
    /// What shows where no picture covers the frame, for a project's first
    /// timeline; see `VideoSettings::canvas`. Opaque black for a recents
    /// entry written before there was one.
    #[serde(
        default = "opaque_black",
        deserialize_with = "concat_project::model::rgba_array"
    )]
    pub canvas: [u8; 4],
    /// Milliseconds since the epoch.
    pub opened_at: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    /// The version of the app that wrote the file, under whichever name the
    /// app had at the time. Informational: nothing reads it back.
    #[serde(alias = "wolfcut")]
    concat: String,
    name: String,
    video: Video,
    /// Everything else in the file is ignored when reading settings for the
    /// recents list. `flatten` keeps it from being dropped on a rewrite.
    #[serde(flatten)]
    #[allow(dead_code)]
    rest: serde_json::Map<String, serde_json::Value>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Video {
    width: u32,
    height: u32,
    rate_num: i64,
    rate_den: i64,
    /// `#rrggbb` or `#rrggbbaa`, left out while opaque black; see
    /// `VideoSettings::canvas`.
    #[serde(
        default = "opaque_black",
        skip_serializing_if = "is_black",
        with = "concat_project::model::hex_rgba"
    )]
    canvas: [u8; 4],
}

fn opaque_black() -> [u8; 4] {
    concat_project::model::OPAQUE_BLACK
}

fn is_black(rgba: &[u8; 4]) -> bool {
    *rgba == concat_project::model::OPAQUE_BLACK
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

/// Creates the project folder and writes its manifest.
///
/// Refuses to touch a folder that already holds a manifest. Overwriting
/// someone's edit because they reused a name is not a recoverable mistake.
/// Uses the legacy opaque black canvas; see [`create_with_canvas`] to choose it.
pub fn create(
    location: &str,
    name: &str,
    width: u32,
    height: u32,
    rate_num: i64,
    rate_den: i64,
) -> Result<ProjectInfo, String> {
    create_with_canvas(
        location,
        name,
        width,
        height,
        rate_num,
        rate_den,
        concat_project::model::OPAQUE_BLACK,
    )
}

/// Create a project with an explicit straight RGBA canvas.
pub fn create_with_canvas(
    location: &str,
    name: &str,
    width: u32,
    height: u32,
    rate_num: i64,
    rate_den: i64,
    canvas: [u8; 4],
) -> Result<ProjectInfo, String> {
    let root = Path::new(location).join(folder_name(name));
    let manifest = root.join(MANIFEST);

    // Any name counts as an existing project - a legacy folder must be
    // just as safe from being clobbered as a new one.
    if is_project(&root) {
        return Err(format!(
            "a Clovercut project already exists at {}",
            root.display()
        ));
    }

    std::fs::create_dir_all(&root)
        .map_err(|error| format!("could not create {}: {error}", root.display()))?;

    // Settings only: a fresh project has no edit yet. The full document -
    // timelines included - is written by the session's save from the first
    // change.
    let document = Manifest {
        concat: env!("CARGO_PKG_VERSION").to_owned(),
        name: name.to_owned(),
        video: Video {
            width,
            height,
            rate_num,
            rate_den,
            canvas,
        },
        rest: serde_json::Map::new(),
    };

    let encoded = serde_json::to_vec_pretty(&document)
        .map_err(|error| format!("could not encode the manifest: {error}"))?;
    std::fs::write(&manifest, encoded)
        .map_err(|error| format!("could not write {}: {error}", manifest.display()))?;

    Ok(ProjectInfo {
        path: root.to_string_lossy().into_owned(),
        name: name.to_owned(),
        width,
        height,
        rate_num,
        rate_den,
        canvas,
        opened_at: now_millis(),
    })
}

/// A snapshot's place in this process's write order.
///
/// Minted by [`ticket`] where a document is captured - on the thread that
/// captures it, before the write is handed to a worker - and carried to
/// [`save_ordered`], where the write happens. Two snapshots of one project
/// are written in ticket order, so a worker that finishes late cannot put an
/// older document back on disk after a newer one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ticket(u64);

/// Mints the next ticket; see [`Ticket`].
///
/// The counter is process-wide, so tickets are monotonic for every project,
/// and therefore for each project on its own. It is not shared with another
/// process; see [`save_ordered`] for what that leaves unordered.
pub fn ticket() -> Ticket {
    Ticket(NEXT_TICKET.fetch_add(1, Ordering::Relaxed))
}

static NEXT_TICKET: AtomicU64 = AtomicU64::new(1);

/// What an ordered save did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Saved {
    /// Replacement succeeded. On Linux its parent-directory sync also
    /// succeeded; other platforms retain their existing file-sync contract.
    Written,
    /// Replacement succeeded, but Linux directory durability was not confirmed.
    /// The current manifest is saved and must not be rolled back. Closing is safe
    /// under the approved policy, with this warning shown to the caller.
    CommittedButUnconfirmed(String),
    /// A snapshot minted after this one was already written, so this older
    /// document was left alone rather than put back on disk. Nothing went
    /// wrong: the project is saved, to the newer document.
    Superseded,
}

impl Saved {
    /// A visible warning; never treat this as a pre-commit save failure.
    pub fn warning(&self) -> Option<&str> {
        match self {
            Self::CommittedButUnconfirmed(warning) => Some(warning),
            Self::Written | Self::Superseded => None,
        }
    }
}

/// One project's writes: the lock that runs them one at a time, and the
/// highest ticket already on disk.
struct Writes {
    /// Held through replacement and directory sync. The value retains any
    /// warning about the latest committed ticket for superseded callers.
    writing: Mutex<Option<String>>,
    /// The highest ticket whose document reached the manifest. Read and
    /// written under `writing`, so the check that skips an older snapshot
    /// and the write that follows it cannot be split by another writer.
    written: AtomicU64,
}

/// The per-project write state, keyed by the folder as the filesystem
/// spells it; see [`project_key`].
fn writes() -> &'static Mutex<HashMap<PathBuf, Arc<Writes>>> {
    static WRITES: OnceLock<Mutex<HashMap<PathBuf, Arc<Writes>>>> = OnceLock::new();
    WRITES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// One key per project folder: the real path where the filesystem will say
/// it, so `/var` and `/private/var`, a trailing slash, a symlinked parent
/// and a different case on a case-insensitive volume all name one project.
/// The path as it was given when it cannot be resolved, which still names
/// the folder it was given.
fn project_key(root: &Path) -> PathBuf {
    std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf())
}

/// The write state for one project folder.
fn write_state(key: &Path) -> Arc<Writes> {
    let mut all = writes()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Arc::clone(all.entry(key.to_path_buf()).or_insert_with(|| {
        Arc::new(Writes {
            writing: Mutex::new(None),
            written: AtomicU64::new(0),
        })
    }))
}

/// Writes the whole project document to the project's manifest, now.
///
/// The document is passed through as opaque JSON rather than being mirrored
/// into Rust types: the engine (`concat-project`) owns the canonical model and
/// produced this document, and the host has no decisions to make about its
/// contents beyond writing it safely.
///
/// The write is ordered like [`save_ordered`], with its ticket minted here: a
/// caller that captured the document and writes it at once - the API, a
/// template - is in call order already. A caller that captures a document on
/// one thread and writes it on another (the window's autosave) mints the
/// ticket where it captures the document and calls [`save_ordered`] instead.
pub fn save(path: &str, document: &serde_json::Value) -> Result<Saved, String> {
    save_ordered(path, document, ticket())
}

/// Writes a document captured at `ticket`, in this process's write order.
///
/// A snapshot older than the one already on disk is skipped whole - see
/// [`Saved`] - so a worker that finishes late cannot put an older document
/// back over a newer one, whatever order the two are scheduled in. A write
/// that fails is always a failure: a document that should have been written
/// and could not returns the error, never [`Saved::Superseded`]. After a
/// successful rename, directory-sync failure is instead an explicit
/// [`Saved::CommittedButUnconfirmed`]: the ticket is committed, close may
/// proceed, and callers must show its warning. A superseded caller also
/// receives any outstanding warning for the latest committed ticket.
///
/// The temporary file is this call's own (`create_new`), so two saves -
/// including ones in different processes on the same folder - never write one
/// another's bytes, and the rename over the manifest is atomic on a local
/// disk (not always on FAT or a network share, where it is still one call
/// that replaces or fails). What a folder shared between processes does not get is the
/// order: each process counts tickets on its own, so a stale snapshot in one
/// process can still land after a newer document written by another.
/// Ordering across processes would need a lock both honour, and a project
/// folder has none today.
pub fn save_ordered(
    path: &str,
    document: &serde_json::Value,
    ticket: Ticket,
) -> Result<Saved, String> {
    save_ordered_with_sync(path, document, ticket, sync_directory)
}

// The injectable operation runs only AFTER replacement and ticket publication.
// No environment switches or process-wide fault hooks enter production saving.
fn save_ordered_with_sync(
    path: &str,
    document: &serde_json::Value,
    ticket: Ticket,
    sync: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<Saved, String> {
    let root = PathBuf::from(path);
    std::fs::create_dir_all(&root)
        .map_err(|error| format!("could not create {}: {error}", root.display()))?;

    let state = write_state(&project_key(&root));
    // Held across the write: the check below and the write it decides are
    // one step, so two saves cannot both decide to write and have the older
    // one land second.
    let mut warning = state
        .writing
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if ticket.0 < state.written.load(Ordering::Acquire) {
        return Ok(match warning.as_ref() {
            Some(message) => Saved::CommittedButUnconfirmed(message.clone()),
            None => Saved::Superseded,
        });
    }

    let encoded = serde_json::to_vec_pretty(document)
        .map_err(|error| format!("could not encode the project: {error}"))?;
    write_manifest(&root, &encoded)?;
    // Rename is the commit point, regardless of any later sync failure.
    state.written.store(ticket.0, Ordering::Release);
    *warning = Some(durability_warning(&root, "directory sync did not complete"));
    match sync(&root) {
        Ok(()) => {
            *warning = None;
            Ok(Saved::Written)
        }
        Err(error) => {
            let message = durability_warning(&root, &error);
            log::warn!("{message}");
            *warning = Some(message.clone());
            Ok(Saved::CommittedButUnconfirmed(message))
        }
    }
}

fn durability_warning(root: &Path, error: &str) -> String {
    format!(
        "Project saved, but durability could not be confirmed for {}: {error}. \
         The saved project is readable; a power loss could lose this update. \
         You can close, or save again to retry confirmation.",
        root.display()
    )
}

#[cfg(target_os = "linux")]
pub(crate) fn sync_directory(root: &Path) -> Result<(), String> {
    let directory = std::fs::File::open(root)
        .map_err(|error| format!("could not open the project directory for sync: {error}"))?;
    directory
        .sync_all()
        .map_err(|error| format!("could not sync the project directory: {error}"))
}

// Preserve the existing file-sync + rename contract on Windows and other targets.
// Written on those targets does not claim parent-directory durability.
#[cfg(not(target_os = "linux"))]
pub(crate) fn sync_directory(_root: &Path) -> Result<(), String> {
    Ok(())
}

/// The temporary file a save writes: flushed and renamed into place on the
/// way through, removed on every other way out, so a failure leaves no
/// `.saving` file behind. The name is this call's own - process id and a
/// counter - so no two saves share it.
struct Temporary {
    path: PathBuf,
    file: Option<std::fs::File>,
    renamed: bool,
}

impl Temporary {
    /// Creates a fresh temporary beside the manifest. `create_new` never
    /// reuses or follows a name already there, so it cannot write through a
    /// symlink someone planted and fails rather than sharing a temporary
    /// with another save; a leftover from a crashed run makes it try another
    /// name.
    fn open(root: &Path, name: &str) -> Result<Temporary, String> {
        let mut attempts = 0;
        loop {
            let nonce = NEXT_TEMPORARY.fetch_add(1, Ordering::Relaxed);
            let path = root.join(format!("{name}.saving.{}.{nonce}", std::process::id()));
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(file) => {
                    return Ok(Temporary {
                        path,
                        file: Some(file),
                        renamed: false,
                    });
                }
                Err(error)
                    if error.kind() == std::io::ErrorKind::AlreadyExists && attempts < 16 =>
                {
                    attempts += 1;
                }
                Err(error) => return Err(format!("could not write {}: {error}", path.display())),
            }
        }
    }

    /// Writes `encoded` and flushes its contents before the atomic rename.
    /// Atomic replacement and durability are distinct: flushing the file
    /// reduces power-loss risk, but does not also sync the parent directory.
    fn write(&mut self, encoded: &[u8]) -> Result<(), String> {
        let file = self.file.as_mut().expect("a fresh temporary");
        std::io::Write::write_all(file, encoded)
            .map_err(|error| format!("could not write {}: {error}", self.path.display()))?;
        file.sync_all()
            .map_err(|error| format!("could not flush {}: {error}", self.path.display()))
    }

    /// Closes the file and renames it over the manifest. Every path out but
    /// this one removes the temporary when the value drops.
    fn commit(&mut self, manifest: &Path) -> Result<(), String> {
        // Closed first, so the name is free for Windows to replace.
        self.file.take();
        // A scanner, a sync client or a backup tool holding the manifest a
        // moment makes Windows refuse the replace (access denied, sharing
        // violation). That passes; a close that failed on it would not.
        let mut wait = std::time::Duration::from_millis(50);
        let mut tries = 0;
        loop {
            match std::fs::rename(&self.path, manifest) {
                Ok(()) => break,
                Err(error) if tries < 5 && transient(&error) => {
                    tries += 1;
                    std::thread::sleep(wait);
                    wait *= 2;
                }
                Err(error) => {
                    return Err(format!("could not replace {}: {error}", manifest.display()));
                }
            }
        }
        self.renamed = true;
        Ok(())
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        // The handle goes first: Windows will not take a file back while it
        // is open.
        self.file.take();
        if !self.renamed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Whether a failed replace is another program holding the file for a
/// moment: on Windows, access denied (5) or a sharing violation (32).
/// Elsewhere a rename is not refused that way, so nothing is retried.
fn transient(error: &std::io::Error) -> bool {
    cfg!(windows)
        && (error.kind() == std::io::ErrorKind::PermissionDenied
            || matches!(error.raw_os_error(), Some(5 | 32)))
}

static NEXT_TEMPORARY: AtomicU64 = AtomicU64::new(0);

/// Writes `encoded` to the project's manifest: a temporary of its own,
/// flushed to the disk, then renamed over the manifest, because a save
/// interrupted halfway is worse than no save at all - a truncated manifest
/// loses the project, while a failed rename leaves the previous one intact.
fn write_manifest(root: &Path, encoded: &[u8]) -> Result<(), String> {
    let manifest = manifest_path(root);
    let mut temporary = Temporary::open(root, MANIFEST)?;
    temporary.write(encoded)?;
    temporary.commit(&manifest)
}

/// True when a document carries no edit state at all - the settings-only
/// manifest `create` writes, in a project closed before its first save.
/// Such a document is a legitimately empty project. A document that claims
/// edit state the build then cannot load is a different thing: corrupt.
pub fn is_settings_only(document: &serde_json::Value) -> bool {
    document.is_object()
        && ["timelines", "tracks", "clips", "media"]
            .iter()
            .all(|key| document.get(key).is_none())
}

/// Reads the whole project document back: `None` when the folder has no
/// document yet, an error for one that is there and cannot be read or
/// parsed. The two are kept apart because a caller that treats them alike
/// opens a half-written document as an empty project and saves over it
/// (audit 2026-09-23, #1).
pub fn read_document(path: &str) -> Result<Option<serde_json::Value>, String> {
    let manifest = manifest_path(Path::new(path));
    let bytes = match std::fs::read(&manifest) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("could not read {}: {error}", manifest.display())),
    };
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|error| format!("{} is not a Clovercut project: {error}", manifest.display()))
}

/// Bundles an existing project folder and all referenced media into a self-contained portable directory.
///
/// Copies external media items and fonts into `<target_dir>/assets/`, rewrites
/// their paths to be relative (`assets/...`), and writes a self-contained manifest `concat.json`.
pub fn bundle_project(
    source_project_dir: &Path,
    target_dir: &Path,
    new_name: Option<&str>,
) -> Result<(), String> {
    let manifest_file = manifest_path(source_project_dir);
    if !manifest_file.is_file() {
        return Err(format!(
            "No project manifest found in {}",
            source_project_dir.display()
        ));
    }
    let data = std::fs::read(&manifest_file)
        .map_err(|e| format!("Could not read project manifest: {e}"))?;
    let doc: serde_json::Value =
        serde_json::from_slice(&data).map_err(|e| format!("Could not parse manifest JSON: {e}"))?;

    let mut project =
        from_document(&doc).ok_or_else(|| "Could not decode project document".to_string())?;

    let assets_dir = target_dir.join("assets");
    std::fs::create_dir_all(&assets_dir).map_err(|e| {
        format!(
            "Could not create assets directory {}: {e}",
            assets_dir.display()
        )
    })?;

    // Copy media files and make relative
    for item in &mut project.media {
        if item.placeholder || item.path.trim().is_empty() {
            continue;
        }
        let src_path = if Path::new(&item.path).is_relative() {
            source_project_dir.join(&item.path)
        } else {
            PathBuf::from(&item.path)
        };
        if !src_path.is_file() {
            return Err(format!(
                "Media file '{}' ({}) not found on disk at {}",
                item.name,
                item.id,
                src_path.display()
            ));
        }
        let file_stem = src_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("media");
        let dest_filename = format!("{}-{}", item.id, file_stem);
        let dest_path = assets_dir.join(&dest_filename);
        std::fs::copy(&src_path, &dest_path).map_err(|e| {
            format!(
                "Failed to copy {} to {}: {e}",
                src_path.display(),
                dest_path.display()
            )
        })?;
        item.path = format!("assets/{dest_filename}");
    }

    // Copy fonts and make relative
    for (idx, font) in project.fonts.iter_mut().enumerate() {
        if font.path.trim().is_empty() {
            continue;
        }
        let src_path = if Path::new(&font.path).is_relative() {
            source_project_dir.join(&font.path)
        } else {
            PathBuf::from(&font.path)
        };
        if src_path.is_file() {
            let file_stem = src_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("font.ttf");
            let dest_filename = format!("font{idx}-{file_stem}");
            let dest_path = assets_dir.join(&dest_filename);
            let _ = std::fs::copy(&src_path, &dest_path);
            font.path = format!("assets/{dest_filename}");
        }
    }

    let mut settings = DocumentSettings::from_document(&doc);
    if let Some(name) = new_name {
        settings.name = name.to_owned();
    }
    let new_doc = to_document(&settings, &project);
    let encoded = serde_json::to_vec_pretty(&new_doc)
        .map_err(|e| format!("Could not encode bundled project: {e}"))?;
    std::fs::write(target_dir.join(MANIFEST), encoded)
        .map_err(|e| format!("Could not write bundled manifest: {e}"))?;

    Ok(())
}

/// Reads an existing project's settings.
pub fn open(path: &str) -> Result<ProjectInfo, String> {
    let root = PathBuf::from(path);
    let manifest = manifest_path(&root);

    let bytes = std::fs::read(&manifest)
        .map_err(|error| format!("could not read {}: {error}", manifest.display()))?;
    let document: Manifest = serde_json::from_slice(&bytes)
        .map_err(|error| format!("{} is not a Clovercut project: {error}", manifest.display()))?;

    if document.video.rate_den == 0 {
        return Err(format!("{} has an invalid frame rate", manifest.display()));
    }

    Ok(ProjectInfo {
        path: root.to_string_lossy().into_owned(),
        name: document.name,
        width: document.video.width,
        height: document.video.height,
        canvas: document.video.canvas,
        rate_num: document.video.rate_num,
        rate_den: document.video.rate_den,
        opened_at: now_millis(),
    })
}

/// Moves a project to the front of the recents list.
pub fn remember(config: &Path, project: &ProjectInfo) -> Result<(), String> {
    let _changing = recents_lock();
    let mut entries = read_recents(config);
    entries.retain(|entry| !same_path(&entry.path, &project.path));
    entries.insert(0, project.clone());
    write_recents(config, &entries)
}

/// The recents list, most recent first, with vanished folders dropped.
///
/// Filtering on read rather than pruning on write means a project on a drive
/// that happens to be unplugged comes back when the drive does.
pub fn list(config: &Path) -> Vec<ProjectInfo> {
    read_recents(config)
        .into_iter()
        .filter(|entry| is_project(Path::new(&entry.path)))
        .collect()
}

/// One row of the recents list as the launch screen shows it.
#[derive(Clone, Debug)]
pub struct Recent {
    /// What the list remembers of it.
    pub info: ProjectInfo,
    /// The folder is there and still holds a project. One on a drive that
    /// is unplugged is not, and the launch screen shows it as missing
    /// rather than dropping it, so the person sees where it went and can
    /// forget it - and it comes back by itself when the drive does.
    pub present: bool,
    /// When the project was last written, in milliseconds since the epoch:
    /// the manifest's own time, which every autosave moves. None for a
    /// missing folder, or a file system that keeps no times.
    pub edited_at: Option<u64>,
}

/// The recents list, most recent first, missing folders included and
/// marked. One stat per project, so it is read when the list changes and
/// not on every frame.
pub fn recents(config: &Path) -> Vec<Recent> {
    read_recents(config)
        .into_iter()
        .map(|info| {
            let manifest = manifest_path(Path::new(&info.path));
            let meta = std::fs::metadata(&manifest)
                .ok()
                .filter(|meta| meta.is_file());
            let edited_at = meta
                .as_ref()
                .and_then(|meta| meta.modified().ok())
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|elapsed| elapsed.as_millis() as u64);
            Recent {
                present: meta.is_some(),
                edited_at,
                info,
            }
        })
        .collect()
}

/// Removes one project from the list. The folder itself is left alone.
pub fn forget(config: &Path, path: &str) -> Result<(), String> {
    let _changing = recents_lock();
    let mut entries = read_recents(config);
    entries.retain(|entry| !same_path(&entry.path, path));
    write_recents(config, &entries)
}

fn read_recents(config: &Path) -> Vec<ProjectInfo> {
    // A missing or corrupt list is not an error worth showing anyone; it just
    // means there is no history yet.
    std::fs::read(config.join(RECENTS))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Serialises each recents read/modify/write across the UI and API.
fn recents_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn write_recents(config: &Path, entries: &[ProjectInfo]) -> Result<(), String> {
    std::fs::create_dir_all(config)
        .map_err(|error| format!("could not create {}: {error}", config.display()))?;

    let encoded = serde_json::to_vec_pretty(entries)
        .map_err(|error| format!("could not encode the recents list: {error}"))?;
    let mut temporary = Temporary::open(config, RECENTS)?;
    temporary.write(&encoded)?;
    temporary.commit(&config.join(RECENTS))
}

/// Match the path rules used for bin media: Windows ignores ASCII case and
/// accepts either slash; elsewhere case and literal backslashes are significant.
/// A trailing platform separator still names the same folder.
fn same_path(left: &str, right: &str) -> bool {
    if cfg!(windows) {
        let spelled = |path: &str| path.replace('/', "\\").trim_end_matches('\\').to_owned();
        spelled(left).eq_ignore_ascii_case(&spelled(right))
    } else {
        left.trim_end_matches('/') == right.trim_end_matches('/')
    }
}

/// Turns a project name into something a filesystem will accept. Also used
/// for template bundle folders and the files inside them.
pub fn folder_name(name: &str) -> String {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|character| {
            if character.is_control() || r#"<>:"/\|?*"#.contains(character) {
                '-'
            } else {
                character
            }
        })
        .collect();

    // Windows refuses names ending in a dot or a space.
    let trimmed = cleaned.trim_matches(['.', ' ']);
    if trimmed.is_empty() {
        "Untitled project".to_owned()
    } else if is_device_name(trimmed) {
        // A folder called `NUL` is made, but nothing can be written in it.
        format!("_{trimmed}")
    } else {
        trimmed.to_owned()
    }
}

/// Whether Windows takes `name` for a device - `CON`, `NUL`, `COM1` and
/// the rest - rather than a file. Only the part before the first dot
/// counts, so `nul.mp4` is the device too.
fn is_device_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    let stem = stem.to_ascii_uppercase();
    let port = |prefix: &str| {
        stem.strip_prefix(prefix).is_some_and(|number| {
            matches!(number.as_bytes(), [b'0'..=b'9']) || matches!(number, "¹" | "²" | "³")
        })
    };
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || port("COM") || port("LPT")
}

/// Removes regenerable artwork and waveform entries from a project folder.
///
/// The cache also contains clip-owned Enhance/Reverse copies and freeze frames,
/// including files needed by unsaved edits and undo. Never sweep the whole cache
/// or infer ownership only from the last saved manifest. Keep unknown entries,
/// audio/proxy working directories and linked cache roots untouched.
pub fn clear_cache(path: &str) -> Result<usize, String> {
    let root = Path::new(path);
    if !is_project(root) {
        return Err(format!("{path} is not a project folder"));
    }
    let cache_dir = root.join("cache");
    let metadata = match std::fs::symlink_metadata(&cache_dir) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(format!("cannot inspect {}: {error}", cache_dir.display())),
    };
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(format!(
            "refusing non-directory or linked cache {}",
            cache_dir.display()
        ));
    }
    let entries = std::fs::read_dir(&cache_dir)
        .map_err(|error| format!("cannot read {}: {error}", cache_dir.display()))?;
    let mut count = 0;
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read cache entry: {error}"))?;
        let path = entry.path();
        let kind = entry
            .file_type()
            .map_err(|error| format!("cannot inspect {}: {error}", path.display()))?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let peaks = name
            .strip_suffix(".peaks")
            .and_then(|stem| stem.split('-').next())
            .is_some_and(|key| key.len() == 16 && key.bytes().all(|byte| byte.is_ascii_hexdigit()));
        let (removed, result) = if kind.is_dir() && name == "art" {
            (count_files(&path), std::fs::remove_dir_all(&path))
        } else if kind.is_file() && (name == "poster.jpg" || peaks) {
            (1, std::fs::remove_file(&path))
        } else {
            continue;
        };
        match result {
            Ok(()) => count += removed,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("cannot remove {}: {error}", path.display())),
        }
    }
    Ok(count)
}

/// Best-effort count for the toast; directory links are entries, never traversed.
fn count_files(dir: &Path) -> usize {
    let mut stack = vec![dir.to_owned()];
    let mut count = 0;
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                stack.push(entry.path());
            } else {
                count += 1;
            }
        }
    }
    count
}
#[cfg(test)]
mod tests {
    use super::*;

    /// A recents list written while the canvas was three channels still
    /// reads, each entry opaque, and a four-channel one keeps its alpha
    /// (#456): a list that failed to read would be an empty Start screen.
    /// Projects remembered from many threads at once leave a list that
    /// reads and holds every one of them, and no temporary behind.
    #[test]
    fn recents_remembered_at_once_all_land_and_still_read() {
        let config = PathBuf::from(scratch("recents-at-once"));
        let threads: Vec<_> = (0..8)
            .map(|thread| {
                let config = config.clone();
                std::thread::spawn(move || {
                    for round in 0..10 {
                        let info = ProjectInfo {
                            path: format!("/projects/{thread}-{round}-{}", "x".repeat(thread * 40)),
                            name: format!("{thread}-{round}"),
                            width: 8,
                            height: 8,
                            rate_num: 30,
                            rate_den: 1,
                            canvas: [0, 0, 0, 255],
                            opened_at: round,
                        };
                        remember(&config, &info).expect("remembers");
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().expect("a thread");
        }
        let bytes = std::fs::read(config.join(RECENTS)).expect("a list");
        let read: Vec<ProjectInfo> = serde_json::from_slice(&bytes).expect("reads");
        assert_eq!(read.len(), 80);
        let left: Vec<_> = std::fs::read_dir(&config)
            .expect("the folder")
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().contains(".saving."))
            .collect();
        assert!(left.is_empty(), "no temporary is left behind");
    }

    #[test]
    fn recents_with_a_three_channel_canvas_still_read() {
        let entry = |canvas: &str| {
            format!(
                r#"{{"path":"/p","name":"p","width":8,"height":8,"rateNum":30,"rateDen":1,"canvas":{canvas},"openedAt":1}}"#
            )
        };
        let list = format!("[{},{}]", entry("[0,177,64]"), entry("[0,0,0,0]"));
        let read: Vec<ProjectInfo> = serde_json::from_str(&list).expect("reads");
        assert_eq!(read[0].canvas, [0, 177, 64, 255]);
        assert_eq!(read[1].canvas, [0, 0, 0, 0]);
    }

    #[test]
    fn cache_cleanup_preserves_generated_media_and_unknown_files() {
        let scratch = tempfile::tempdir().unwrap();
        let project = create(scratch.path().to_str().unwrap(), "Cache", 64, 36, 24, 1).unwrap();
        let cache = Path::new(&project.path).join("cache");
        // These assets are deliberately absent from the saved manifest:
        // unsaved edits and undo can still own them.
        let retained = [
            "enhance-0123456789abcdef-2x.mp4",
            "enhance-0123456789abcdef-2x.png",
            "reverse-0123456789abcdef-0-2000.mp4",
            "freeze-c1-1000.jpg",
            "audio/decoded.pcm",
            "proxy/preview.mp4",
            "custom/owned.jpg",
            "notes.txt",
            "notes.peaks",
        ];
        let disposable = [
            "art/source.thumb.jpg",
            "art/nested/source.strip.jpg",
            "0123456789abcdef-b1000-origin-v2.peaks",
            "poster.jpg",
        ];
        for name in retained.iter().chain(disposable.iter()) {
            let file = cache.join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, name.as_bytes()).unwrap();
        }
        let count = clear_cache(&project.path).unwrap();
        for name in retained {
            assert_eq!(
                std::fs::read(cache.join(name)).unwrap_or_default(),
                name.as_bytes(),
                "cache cleanup must preserve project media and unknown content: {name}"
            );
        }
        assert_eq!(count, disposable.len());
        for name in disposable {
            assert!(!cache.join(name).exists());
        }
        assert!(is_project(Path::new(&project.path)));
        assert_eq!(clear_cache(&project.path).unwrap(), 0);
    }

    #[test]
    fn cache_cleanup_refuses_folders_without_a_project_manifest() {
        let scratch = tempfile::tempdir().unwrap();
        let cache = scratch.path().join("cache");
        std::fs::create_dir(&cache).unwrap();
        std::fs::write(cache.join("poster.jpg"), b"not our cache").unwrap();
        assert!(clear_cache(scratch.path().to_str().unwrap()).is_err());
        assert_eq!(
            std::fs::read(cache.join("poster.jpg")).unwrap(),
            b"not our cache"
        );
    }

    #[test]
    fn recents_keep_large_libraries_and_deduplicate_paths() {
        let scratch = tempfile::tempdir().unwrap();
        for index in 0..105 {
            let project = ProjectInfo {
                path: format!("/projects/{index}"),
                name: format!("Project {index}"),
                width: 1920,
                height: 1080,
                canvas: [0, 0, 0, 255],
                rate_num: 30,
                rate_den: 1,
                opened_at: index,
            };
            remember(scratch.path(), &project).unwrap();
        }
        let mut entries = read_recents(scratch.path());
        assert_eq!(entries.len(), 105);
        let mut oldest = entries.pop().unwrap();
        oldest.name = "Renamed".into();
        remember(scratch.path(), &oldest).unwrap();
        let entries = read_recents(scratch.path());
        assert_eq!(entries.len(), 105);
        assert_eq!(entries[0].name, "Renamed");
        forget(scratch.path(), &oldest.path).unwrap();
        assert_eq!(read_recents(scratch.path()).len(), 104);
    }

    #[cfg(unix)]
    #[test]
    fn cache_cleanup_does_not_follow_directory_symlinks() {
        use std::os::unix::fs::symlink;
        let scratch = tempfile::tempdir().unwrap();
        let project = create(scratch.path().to_str().unwrap(), "Links", 64, 36, 24, 1).unwrap();
        let cache = Path::new(&project.path).join("cache");
        let outside = scratch.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("poster.jpg"), b"external file").unwrap();
        symlink(&outside, &cache).unwrap();
        assert!(
            clear_cache(&project.path).is_err(),
            "refuse a linked cache root"
        );
        assert_eq!(
            std::fs::read(outside.join("poster.jpg")).unwrap(),
            b"external file"
        );
        std::fs::remove_file(&cache).unwrap();
        std::fs::create_dir(&cache).unwrap();
        symlink(&outside, cache.join("art")).unwrap();
        assert_eq!(clear_cache(&project.path).unwrap(), 0);
        assert!(
            cache
                .join("art")
                .symlink_metadata()
                .unwrap()
                .file_type()
                .is_symlink()
        );
        std::fs::remove_file(cache.join("art")).unwrap();
        std::fs::create_dir(cache.join("art")).unwrap();
        std::fs::write(cache.join("art/thumbnail.jpg"), b"regenerable").unwrap();
        symlink(&outside, cache.join("art/external")).unwrap();
        assert_eq!(clear_cache(&project.path).unwrap(), 2);
        assert!(!cache.join("art").exists());
        assert_eq!(
            std::fs::read(outside.join("poster.jpg")).unwrap(),
            b"external file"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn recents_keep_distinct_unix_paths_when_remembering_and_forgetting() {
        let root = tempfile::tempdir().unwrap();
        let config = root.path().join("config");
        let location = root.path().to_str().unwrap();
        let upper = create(location, "Film", 64, 36, 24, 1).unwrap();
        let lower = create(location, "film", 64, 36, 24, 1).unwrap();
        remember(&config, &upper).unwrap();
        remember(&config, &lower).unwrap();
        assert_eq!(
            list(&config).len(),
            2,
            "case-distinct projects must both remain"
        );
        forget(&config, &upper.path).unwrap();
        let retained = list(&config);
        assert_eq!(retained.len(), 1);
        assert_eq!(retained[0].path, lower.path);

        // A literal backslash is part of a Unix name, even at the end.
        // Missing projects remain in recents too, so no fixture file is needed.
        let mut backslash = lower.clone();
        backslash.path.push('\\');
        remember(&config, &backslash).unwrap();
        assert_eq!(read_recents(&config).len(), 2);
        forget(&config, &format!("{}/", lower.path)).unwrap();
        let retained = read_recents(&config);
        assert_eq!(retained.len(), 1);
        assert_eq!(retained[0].path, backslash.path);
        assert!(is_project(Path::new(&upper.path)));
        assert!(is_project(Path::new(&lower.path)));
    }

    #[test]
    fn sanitises_names_windows_would_reject() {
        assert_eq!(folder_name("My: Project?"), "My- Project-");
        assert_eq!(folder_name("  trailing.  "), "trailing");
        assert_eq!(folder_name("..."), "Untitled project");
        assert_eq!(folder_name(""), "Untitled project");
    }

    #[test]
    fn device_names_get_a_folder_windows_will_open() {
        for name in [
            "NUL", "con", "Aux", "prn", "COM1", "lpt9", "nul.mp4", "CON .txt",
        ] {
            assert_eq!(folder_name(name), format!("_{name}"));
        }
        // Only the device names themselves, not names that start like them.
        assert_eq!(folder_name("Console"), "Console");
        assert_eq!(folder_name("COM10"), "COM10");
        assert_eq!(folder_name("nul-and-void"), "nul-and-void");
    }

    #[test]
    fn a_project_named_nul_is_created_and_reads_back() {
        let location = scratch("device-name");
        let info = create(&location, "nul", 1920, 1080, 30, 1).expect("creates");
        assert!(is_project(Path::new(&info.path)));
        assert_eq!(info.name, "nul");
    }

    #[test]
    fn a_legacy_manifest_keeps_its_name() {
        for legacy in LEGACY_MANIFESTS {
            let scratch = std::env::temp_dir().join(format!("concat-legacy-{legacy}-test"));
            let _ = std::fs::remove_dir_all(&scratch);
            std::fs::create_dir_all(&scratch).expect("scratch dir");
            // A fresh folder resolves to the current name...
            assert!(manifest_path(&scratch).ends_with(MANIFEST));
            assert!(!is_project(&scratch));
            // ...a pre-rename project keeps the manifest it has, forever...
            std::fs::write(scratch.join(legacy), b"{}").expect("writes");
            assert!(manifest_path(&scratch).ends_with(legacy));
            assert!(is_project(&scratch));
            // ...and the current name wins only where it actually exists.
            std::fs::write(scratch.join(MANIFEST), b"{}").expect("writes");
            assert!(manifest_path(&scratch).ends_with(MANIFEST));
            let _ = std::fs::remove_dir_all(&scratch);
        }
    }

    #[test]
    fn a_manifest_under_any_of_its_names_opens() {
        let scratch = std::env::temp_dir().join("concat-manifest-key-test");
        let _ = std::fs::remove_dir_all(&scratch);
        std::fs::create_dir_all(&scratch).expect("scratch dir");
        for key in ["concat", "wolfcut"] {
            let document = serde_json::json!({
                key: "0.2.0",
                "name": "Old",
                "video": { "width": 1920, "height": 1080, "rateNum": 30, "rateDen": 1 },
            });
            std::fs::write(
                scratch.join(MANIFEST),
                serde_json::to_vec(&document).unwrap(),
            )
            .expect("writes");
            let info = open(&scratch.to_string_lossy()).expect("opens");
            assert_eq!((info.width, info.height, info.rate_num), (1920, 1080, 30));
        }
        let _ = std::fs::remove_dir_all(&scratch);
    }

    #[test]
    fn a_fresh_manifest_is_settings_only_and_a_saved_edit_is_not() {
        // Exactly what `create` writes: settings, no edit state.
        let fresh = serde_json::json!({
            "concat": "0.2.0",
            "name": "Untitled project",
            "video": { "width": 1080, "height": 1920, "rateNum": 30, "rateDen": 1 },
        });
        assert!(is_settings_only(&fresh));
        // Any edit state present means the document must load or fail loudly.
        assert!(!is_settings_only(&serde_json::json!({ "tracks": [] })));
        assert!(!is_settings_only(
            &serde_json::json!({ "timelines": "garbage" })
        ));
        assert!(!is_settings_only(&serde_json::json!("nonsense")));
    }

    #[test]
    fn paths_follow_platform_case_rules() {
        assert_eq!(same_path("D:\\Work\\Film", "d:\\work\\film"), cfg!(windows));
        assert!(!same_path("D:\\Work\\Film", "D:\\Work\\Other"));
        assert!(same_path("/work/film/", "/work/film"));
    }

    #[cfg(windows)]
    #[test]
    fn either_slash_names_the_same_folder_on_windows() {
        assert!(same_path(
            "C:\\Temp\\.tmp1\\Round trip",
            "C:\\Temp\\.tmp1/Round trip"
        ));
        assert!(same_path("C:/Work/Film/", "c:\\work\\film"));
    }

    /// A project folder of this test's own, swept if it is already there.
    fn scratch(name: &str) -> String {
        let root =
            std::env::temp_dir().join(format!("concat-projects-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("scratch dir");
        root.to_string_lossy().into_owned()
    }

    /// A whole document, as a save writes one.
    fn document(marker: &str) -> serde_json::Value {
        serde_json::json!({ "marker": marker, "tracks": [] })
    }

    /// How many temporary files a folder holds: none, after any save.
    fn temporaries(root: &str) -> usize {
        std::fs::read_dir(root)
            .expect("reads the scratch")
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(&format!("{MANIFEST}.saving"))
            })
            .count()
    }

    #[test]
    fn a_late_snapshot_never_lands_after_a_newer_one() {
        let root = scratch("late-snapshot");
        let older = document("older");
        let newer = document("newer");
        // Minted where each document is captured: the older one first.
        let older_ticket = ticket();
        let newer_ticket = ticket();
        // The newer worker finishes first, the older one arrives after it -
        // the order two workers on the pool can take.
        assert_eq!(
            save_ordered(&root, &newer, newer_ticket).expect("writes"),
            Saved::Written
        );
        assert_eq!(
            save_ordered(&root, &older, older_ticket).expect("skips, it does not fail"),
            Saved::Superseded
        );
        assert_eq!(
            read_document(&root).expect("reads"),
            Some(newer),
            "the newer document stands"
        );
        assert_eq!(temporaries(&root), 0, "no temporary is left behind");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn concurrent_saves_keep_the_document_readable() {
        let root = scratch("concurrent");
        const SAVES: usize = 8;
        let documents: Vec<serde_json::Value> = (0..SAVES)
            .map(|index| document(&format!("doc-{index}")))
            .collect();
        let tickets: Vec<Ticket> = (0..SAVES).map(|_| ticket()).collect();
        std::thread::scope(|scope| {
            for (document, ticket) in documents.iter().zip(&tickets) {
                let root = root.clone();
                scope.spawn(move || {
                    save_ordered(&root, document, *ticket).expect("a save that cannot fail here");
                });
            }
        });
        assert_eq!(
            read_document(&root).expect("reads"),
            Some(documents[SAVES - 1].clone()),
            "the last ticket's document stands, whatever order the workers took"
        );
        assert_eq!(temporaries(&root), 0, "no temporary is left behind");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_older_ticket_is_skipped_and_a_real_failure_is_not() {
        let root = scratch("skip-or-fail");
        let first = ticket();
        let second = ticket();
        save_ordered(&root, &document("one"), first).expect("writes");
        save_ordered(&root, &document("two"), second).expect("writes");
        // An older ticket is a skip, told apart from a failure.
        assert_eq!(
            save_ordered(&root, &document("stale"), Ticket(first.0)).expect("not an error"),
            Saved::Superseded
        );
        assert_eq!(read_document(&root).expect("reads"), Some(document("two")));

        // A write that truly cannot happen is an error, never a skip.
        let blocked = scratch("skip-or-fail-blocked");
        let manifest = Path::new(&blocked).join(MANIFEST);
        std::fs::create_dir(&manifest).expect("the manifest spot");
        std::fs::write(manifest.join("kept"), b"kept").expect("something worth keeping");
        let error = save_ordered(&blocked, &document("three"), ticket())
            .expect_err("cannot replace a directory");
        assert!(!error.is_empty());
        assert!(
            manifest.join("kept").exists(),
            "what was there is untouched"
        );
        assert_eq!(
            temporaries(&blocked),
            0,
            "the temporary is cleaned up on failure"
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&blocked);
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_save_keeps_the_document_it_had() {
        use std::os::unix::fs::PermissionsExt;

        let root = scratch("keeps-document");
        let saved = document("saved");
        save(&root, &saved).expect("first save");
        let manifest = Path::new(&root).join(MANIFEST);
        let before = std::fs::read(&manifest).expect("reads");

        // A folder that refuses new files: the temporary cannot be created.
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o555))
            .expect("read-only folder");
        let probe = Path::new(&root).join("probe");
        if std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&probe)
            .is_ok()
        {
            // A privileged account ignores the permission; nothing to test.
            let _ = std::fs::remove_file(&probe);
            let _ = std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755));
            let _ = std::fs::remove_dir_all(&root);
            return;
        }

        let error = save(&root, &document("next")).expect_err("the folder refuses a temporary");
        assert!(!error.is_empty());
        assert_eq!(
            std::fs::read(&manifest).expect("reads"),
            before,
            "the document that was saved stands"
        );
        assert_eq!(temporaries(&root), 0, "no temporary is left behind");

        let _ = std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755));
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod durability_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn post_commit_failure_keeps_new_bytes_and_order_until_confirmed_retry() {
        for operation in ["directory open", "directory sync"] {
            let scratch = tempfile::tempdir().unwrap();
            let root = scratch.path().to_str().unwrap();
            let old = ticket();
            let new = ticket();
            let document = json!({"test": "new", "opaque": [1, 2]});
            let saved = save_ordered_with_sync(root, &document, new, |directory| {
                assert_eq!(
                    read_document(directory.to_str().unwrap()).unwrap(),
                    Some(document.clone())
                );
                Err(format!("injected {operation} failure"))
            })
            .unwrap();
            let warning = saved.warning().expect("committed but unconfirmed");
            assert!(warning.contains(operation));
            assert!(warning.contains("Project saved"));
            assert!(warning.contains(root));
            assert_eq!(read_document(root).unwrap(), Some(document.clone()));
            assert_eq!(std::fs::read_dir(scratch.path()).unwrap().count(), 1);
            // A stale callback must neither overwrite the committed document nor
            // announce fully confirmed success while its warning is outstanding.
            let stale = save_ordered_with_sync(root, &json!({"test": "stale"}), old, |_| {
                panic!("stale sync")
            })
            .unwrap();
            assert_eq!(stale, saved);
            assert_eq!(read_document(root).unwrap(), Some(document.clone()));
            assert_eq!(
                save_ordered_with_sync(root, &document, ticket(), |_| Ok(())).unwrap(),
                Saved::Written
            );
            assert_eq!(
                save_ordered(root, &json!({"test": "stale"}), old).unwrap(),
                Saved::Superseded
            );
            assert_eq!(read_document(root).unwrap(), Some(document));
        }
    }

    #[test]
    fn pre_commit_replace_failure_never_syncs_or_advances_the_ticket() {
        let scratch = tempfile::tempdir().unwrap();
        let root = scratch.path().to_str().unwrap();
        let old = ticket();
        let new = ticket();
        let manifest = manifest_path(scratch.path());
        std::fs::create_dir(&manifest).unwrap();
        std::fs::write(manifest.join("preserve"), b"recoverable fixture").unwrap();
        let failed = save_ordered_with_sync(root, &json!({"test": "new"}), new, |_| {
            panic!("sync after failed commit")
        });
        assert!(failed.unwrap_err().contains("could not replace"));
        assert_eq!(
            std::fs::read(manifest.join("preserve")).unwrap(),
            b"recoverable fixture"
        );
        assert_eq!(std::fs::read_dir(scratch.path()).unwrap().count(), 1);
        std::fs::remove_file(manifest.join("preserve")).unwrap();
        std::fs::remove_dir(&manifest).unwrap();
        assert_eq!(
            save_ordered(root, &json!({"test": "old retry"}), old).unwrap(),
            Saved::Written
        );
        assert_eq!(
            read_document(root).unwrap(),
            Some(json!({"test": "old retry"}))
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_directory_sync_succeeds_on_the_disposable_fixture() {
        let scratch = tempfile::tempdir().unwrap();
        assert_eq!(
            save(scratch.path().to_str().unwrap(), &json!({"fixture": true})).unwrap(),
            Saved::Written
        );
        sync_directory(scratch.path()).unwrap();
    }

    #[test]
    fn bundle_project_packs_media_and_rewrites_paths() {
        let temp = tempfile::tempdir().unwrap();
        let src_dir = temp.path().join("src_project");
        let dest_dir = temp.path().join("bundled_project");
        std::fs::create_dir_all(&src_dir).unwrap();

        // Create a dummy media file
        let media_file = temp.path().join("video1.mp4");
        std::fs::write(&media_file, b"fake video bytes").unwrap();

        let mut project = concat_project::model::Project::new();
        project.media.push(concat_project::model::MediaItem {
            id: "m1".into(),
            path: media_file.to_string_lossy().into_owned(),
            name: "video1.mp4".into(),
            kind: concat_project::model::MediaKind::Video,
            duration: Some(5.0),
            ..Default::default()
        });
        let settings = DocumentSettings {
            name: "Original Name".into(),
            width: 1920,
            height: 1080,
            rate_num: 30,
            rate_den: 1,
            canvas: [0, 0, 0, 255],
        };
        let doc = to_document(&settings, &project);
        std::fs::write(src_dir.join(MANIFEST), serde_json::to_vec(&doc).unwrap()).unwrap();

        // Bundle into dest_dir with new name
        bundle_project(&src_dir, &dest_dir, Some("Bundled Name")).unwrap();

        assert!(dest_dir.join(MANIFEST).is_file());
        assert!(dest_dir.join("assets/m1-video1.mp4").is_file());
        assert_eq!(
            std::fs::read(dest_dir.join("assets/m1-video1.mp4")).unwrap(),
            b"fake video bytes"
        );

        let bundled_doc = read_document(dest_dir.to_str().unwrap()).unwrap().unwrap();
        assert_eq!(bundled_doc["name"], "Bundled Name");
        let bundled_proj = from_document(&bundled_doc).unwrap();
        assert_eq!(bundled_proj.media[0].path, "assets/m1-video1.mp4");
    }
}
