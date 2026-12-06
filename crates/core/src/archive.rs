//! Archive input abstraction shared by ZIP/CBZ, RAR/CBR, and EPUB processing.

use std::fs::File;
use std::io::Read;
use std::path::Path;

#[cfg(feature = "rar")]
use std::io::{self, Write};

use anyhow::{Context, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    Zip,
    Rar,
    Epub,
}

/// One entry read from an archive. It is held only while that entry is in the
/// bounded processing pipeline; the archive itself is never collected.
pub(crate) struct ArchiveEntry {
    pub(crate) name: String,
    pub(crate) data: Vec<u8>,
    pub(crate) is_directory: bool,
    pub(crate) last_modified: Option<zip::DateTime>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ArchiveMetadata {
    pub(crate) image_count: usize,
    pub(crate) entry_count: usize,
}

/// Classify supported archive paths by extension.
pub fn archive_kind(path: &Path) -> Option<ArchiveKind> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "zip" | "cbz" => Some(ArchiveKind::Zip),
        "rar" | "cbr" => Some(ArchiveKind::Rar),
        "epub" => Some(ArchiveKind::Epub),
        _ => None,
    }
}

pub fn is_supported_archive_path(path: &Path) -> bool {
    archive_kind(path).is_some()
}

/// Read lightweight metadata needed by progress events. ZIP names come from
/// the central directory. RAR parses member headers without returning payloads.
/// EPUB metadata counts only page images referenced by the package spine.
pub(crate) fn archive_metadata(path: &Path) -> Result<ArchiveMetadata> {
    match archive_kind(path) {
        Some(ArchiveKind::Zip) => read_zip_metadata(path),
        Some(ArchiveKind::Rar) => read_rar_metadata(path),
        Some(ArchiveKind::Epub) => crate::epub::read_epub_metadata(path),
        None => anyhow::bail!("Unsupported archive extension: {}", path.display()),
    }
}

pub(crate) enum ArchiveReader {
    Zip {
        archive: zip::ZipArchive<File>,
        next_index: usize,
    },
    Epub {
        archive: zip::ZipArchive<File>,
        pages: Vec<crate::epub::EpubPage>,
        next_index: usize,
    },
    #[cfg(feature = "rar")]
    Rar {
        entries: Vec<RarEntryMetadata>,
        next_index: usize,
        members: rars::MembersIter,
        path: std::path::PathBuf,
    },
    #[cfg(feature = "rar")]
    RarVolumes { reader: RarVolumeReader },
}

#[cfg(feature = "rar")]
pub(crate) struct RarEntryMetadata {
    archive_index: usize,
    raw_name: Vec<u8>,
    name: String,
    is_directory: bool,
    last_modified: Option<zip::DateTime>,
}

impl ArchiveReader {
    pub(crate) fn open(path: &Path) -> Result<Self> {
        match archive_kind(path) {
            Some(ArchiveKind::Zip) => {
                let file = File::open(path)
                    .with_context(|| format!("Failed to open archive: {}", path.display()))?;
                let archive = zip::ZipArchive::new(file)
                    .with_context(|| format!("Failed to open ZIP: {}", path.display()))?;
                Ok(Self::Zip {
                    archive,
                    next_index: 0,
                })
            }
            Some(ArchiveKind::Epub) => {
                let file = File::open(path)
                    .with_context(|| format!("Failed to open EPUB: {}", path.display()))?;
                let mut archive = zip::ZipArchive::new(file).with_context(|| {
                    format!("Failed to open EPUB ZIP container: {}", path.display())
                })?;
                let pages = crate::epub::resolve_epub_pages(&mut archive)
                    .with_context(|| format!("Failed to parse EPUB: {}", path.display()))?;
                Ok(Self::Epub {
                    archive,
                    pages,
                    next_index: 0,
                })
            }
            Some(ArchiveKind::Rar) => open_rar_reader(path),
            None => anyhow::bail!("Unsupported archive extension: {}", path.display()),
        }
    }

    pub(crate) fn next_entry(&mut self) -> Result<Option<ArchiveEntry>> {
        match self {
            Self::Zip {
                archive,
                next_index,
            } => {
                if *next_index >= archive.len() {
                    return Ok(None);
                }
                let index = *next_index;
                *next_index += 1;
                let mut entry = archive.by_index(index)?;
                let name = entry.name().to_string();
                let last_modified = entry.last_modified();
                let is_directory = entry.is_dir();
                let mut data = Vec::new();
                if !is_directory {
                    entry.read_to_end(&mut data)?;
                }
                Ok(Some(ArchiveEntry {
                    name,
                    data,
                    is_directory,
                    last_modified,
                }))
            }
            Self::Epub {
                archive,
                pages,
                next_index,
            } => {
                let Some(page) = pages.get(*next_index) else {
                    return Ok(None);
                };
                *next_index += 1;
                let mut source = archive.by_name(&page.archive_path).with_context(|| {
                    format!("EPUB page image is missing: {}", page.archive_path)
                })?;
                let mut data = Vec::new();
                source.read_to_end(&mut data).with_context(|| {
                    format!("Failed to read EPUB page image: {}", page.archive_path)
                })?;
                Ok(Some(ArchiveEntry {
                    name: page.entry_name.clone(),
                    data,
                    is_directory: false,
                    last_modified: None,
                }))
            }
            #[cfg(feature = "rar")]
            Self::Rar {
                entries,
                next_index,
                members,
                path,
            } => {
                let Some(entry) = entries.get(*next_index) else {
                    return match members.next() {
                        None => Ok(None),
                        Some(Err(error)) => Err(format_rar_error(path, "read_data", error)),
                        Some(Ok((archive_index, _))) => anyhow::bail!(
                            "RAR read failure (unexpected entry {archive_index} after metadata ended): path={}",
                            path.display()
                        ),
                    };
                };
                *next_index += 1;

                if entry.is_directory {
                    return Ok(Some(ArchiveEntry {
                        name: entry.name.clone(),
                        data: Vec::new(),
                        is_directory: true,
                        last_modified: entry.last_modified,
                    }));
                }

                let Some(member) = members.next() else {
                    anyhow::bail!(
                        "RAR read failure (entry payload ended before metadata entry {}): path={}",
                        entry.archive_index,
                        path.display()
                    );
                };
                let (archive_index, data) =
                    member.map_err(|error| format_rar_error(path, "read_data", error))?;
                if archive_index != entry.archive_index {
                    anyhow::bail!(
                        "RAR read failure (entry order mismatch: expected {}, got {archive_index}): path={}",
                        entry.archive_index,
                        path.display()
                    );
                }
                Ok(Some(ArchiveEntry {
                    name: entry.name.clone(),
                    data,
                    is_directory: false,
                    last_modified: entry.last_modified,
                }))
            }
            #[cfg(feature = "rar")]
            Self::RarVolumes { reader } => reader.next_entry(),
        }
    }
}

fn read_zip_metadata(path: &Path) -> Result<ArchiveMetadata> {
    let file =
        File::open(path).with_context(|| format!("Failed to open archive: {}", path.display()))?;
    let mut archive = zip::ZipArchive::new(file)
        .with_context(|| format!("Failed to open ZIP: {}", path.display()))?;
    let mut image_count = 0;
    for index in 0..archive.len() {
        let entry = archive.by_index(index)?;
        if !entry.is_dir() && crate::resize::is_image(entry.name()) {
            image_count += 1;
        }
    }
    Ok(ArchiveMetadata {
        image_count,
        entry_count: archive.len(),
    })
}

#[cfg(feature = "rar")]
fn read_rar_metadata(path: &Path) -> Result<ArchiveMetadata> {
    let archive = read_rar_archive(path, "metadata")?;
    let entries = if archive.is_volume() {
        let archives = read_rar_volume_set(path, archive, "metadata")?;
        read_rar_volume_entries(&archives, path, "metadata")?
    } else {
        read_single_volume_rar_entries(&archive, path, "metadata")?
    };
    let entry_count = entries.len();
    let image_count = entries
        .iter()
        .filter(|entry| !entry.is_directory && crate::resize::is_image(&entry.name))
        .count();
    Ok(ArchiveMetadata {
        image_count,
        entry_count,
    })
}

#[cfg(not(feature = "rar"))]
fn read_rar_metadata(_path: &Path) -> Result<ArchiveMetadata> {
    Ok(ArchiveMetadata {
        // The RAR feature is disabled, so the actual reader will report the
        // feature error after this placeholder metadata path.
        image_count: 0,
        entry_count: 0,
    })
}

#[cfg(feature = "rar")]
fn open_rar_reader(path: &Path) -> Result<ArchiveReader> {
    let archive = read_rar_archive(path, "open")?;
    if archive.is_volume() {
        let archives = read_rar_volume_set(path, archive, "open")?;
        let entries = read_rar_volume_entries(&archives, path, "open")?;
        return Ok(ArchiveReader::RarVolumes {
            reader: RarVolumeReader::start(archives, entries, path)?,
        });
    }

    let entries = read_single_volume_rar_entries(&archive, path, "open")?;
    let payload_indices = entries
        .iter()
        .filter(|entry| !entry.is_directory)
        .map(|entry| entry.archive_index)
        .collect::<Vec<_>>();
    let members = archive
        .read_members_iter(&payload_indices, rars::ArchiveReadOptions::new())
        .map_err(|error| format_rar_error(path, "open", error))?;
    Ok(ArchiveReader::Rar {
        entries,
        next_index: 0,
        members,
        path: path.to_path_buf(),
    })
}

#[cfg(feature = "rar")]
fn read_single_volume_rar_entries(
    archive: &rars::Archive,
    path: &Path,
    phase: &str,
) -> Result<Vec<RarEntryMetadata>> {
    // Keep this fast path limited to one volume; sets use the streaming reader below.
    if archive.is_volume() {
        anyhow::bail!(
            "RAR {phase} failure (multi-volume archive requires its first volume set): path={}",
            path.display()
        );
    }
    let legacy_name_encoding = archive.detect_legacy_name_encoding();
    let mut entries = Vec::new();
    for (archive_index, member) in archive.members().enumerate() {
        if member.meta.is_split_before || member.meta.is_split_after {
            anyhow::bail!(
                "RAR {phase} failure (split entries require multiple volumes): entry={} path={}",
                member.meta.name_lossy(),
                path.display()
            );
        }
        if member.meta.is_redirection {
            anyhow::bail!(
                "RAR {phase} failure (RAR redirections cannot be represented in CBZ output): entry={} path={}",
                member.meta.name_lossy(),
                path.display()
            );
        }

        let name = member
            .decoded_name(legacy_name_encoding)
            .map_err(|error| format_rar_error(path, phase, error))?;
        entries.push(RarEntryMetadata {
            archive_index,
            raw_name: member.meta.name.clone(),
            name: String::from_utf8_lossy(name.as_ref()).into_owned(),
            is_directory: member.meta.is_directory,
            last_modified: rar_last_modified(member.meta.stored_modification_time()),
        });
    }
    Ok(entries)
}

#[cfg(feature = "rar")]
fn read_rar_volume_set(
    path: &Path,
    first: rars::Archive,
    phase: &str,
) -> Result<Vec<rars::Archive>> {
    if first.is_first_volume() == Some(false)
        || rars::volume_name::parse(&rar_volume_naming_path(path))
            .is_some_and(|name| name.index != Some(0))
    {
        anyhow::bail!(
            "RAR {phase} failure (a subsequent volume was opened without the first volume): path={}",
            path.display()
        );
    }

    let mut archives = vec![first];
    let mut index = 1usize;
    loop {
        let first = &archives[0];
        let Some(volume_path) = rar_volume_path(first, path, index) else {
            break;
        };
        if !rar_volume_path_is_file(&volume_path, phase)? {
            if rar_has_later_volume(first, path, index + 1, phase)? {
                anyhow::bail!(
                    "RAR {phase} failure (volume {} is missing before a later volume): path={}",
                    index + 1,
                    path.display()
                );
            }
            break;
        }

        let volume = rars::ArchiveReader::read_path(&volume_path)
            .map_err(|error| format_rar_error(&volume_path, phase, error))?;
        if !volume.is_volume() {
            anyhow::bail!(
                "RAR {phase} failure (expected volume {} but the adjacent file is not a volume): path={}",
                index + 1,
                volume_path.display()
            );
        }
        if rars::volume_name::parse(&volume_path)
            .is_some_and(|name| name.index.is_some_and(|volume_index| volume_index != index))
        {
            anyhow::bail!(
                "RAR {phase} failure (volume filename is out of order): path={}",
                volume_path.display()
            );
        }
        archives.push(volume);
        index = index
            .checked_add(1)
            .ok_or_else(|| anyhow::anyhow!("RAR {phase} failure (too many volumes)"))?;
    }
    Ok(archives)
}

#[cfg(feature = "rar")]
fn rar_volume_naming_path(first_path: &Path) -> std::path::PathBuf {
    let is_cbr = first_path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("cbr"));
    if is_cbr {
        let uppercase = first_path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                extension
                    .chars()
                    .all(|character| !character.is_ascii_lowercase())
            });
        first_path.with_extension(if uppercase { "RAR" } else { "rar" })
    } else {
        first_path.to_path_buf()
    }
}

#[cfg(feature = "rar")]
fn rar_volume_path(
    archive: &rars::Archive,
    first_path: &Path,
    index: usize,
) -> Option<std::path::PathBuf> {
    archive.volume_path(&rar_volume_naming_path(first_path), index)
}

#[cfg(feature = "rar")]
fn rar_volume_path_is_file(path: &Path, phase: &str) -> Result<bool> {
    match std::fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(true),
        Ok(_) => anyhow::bail!(
            "RAR {phase} failure (volume path is not a file): path={}",
            path.display()
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error).with_context(|| {
            format!(
                "RAR {phase} failure (could not inspect volume): path={}",
                path.display()
            )
        }),
    }
}

#[cfg(feature = "rar")]
fn rar_has_later_volume(
    archive: &rars::Archive,
    first_path: &Path,
    first_later_index: usize,
    phase: &str,
) -> Result<bool> {
    let naming_path = rar_volume_naming_path(first_path);
    let Some(first_name) = rars::volume_name::parse(&naming_path) else {
        return Ok(false);
    };
    let parent = first_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let entries = std::fs::read_dir(parent).with_context(|| {
        format!(
            "RAR {phase} failure (could not inspect adjacent volumes): path={}",
            first_path.display()
        )
    })?;
    for entry in entries {
        let entry = entry.with_context(|| {
            format!(
                "RAR {phase} failure (could not inspect adjacent volumes): path={}",
                first_path.display()
            )
        })?;
        let candidate_path = entry.path();
        let Some(candidate) = rars::volume_name::parse(&candidate_path) else {
            continue;
        };
        if candidate.base == first_name.base
            && candidate.naming == archive.volume_naming()
            && candidate
                .index
                .is_some_and(|index| index >= first_later_index)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(feature = "rar")]
fn read_rar_volume_entries(
    archives: &[rars::Archive],
    path: &Path,
    phase: &str,
) -> Result<Vec<RarEntryMetadata>> {
    let legacy_name_encoding = rars::detect_volume_legacy_name_encoding(archives);
    let members =
        rars::volume_members(archives).map_err(|error| format_rar_error(path, phase, error))?;
    let mut entries = Vec::new();
    for member in members {
        if member.meta.is_split_before || member.meta.is_split_after {
            anyhow::bail!(
                "RAR {phase} failure (a required volume is missing for split entry): entry={} path={}",
                member.meta.name_lossy(),
                path.display()
            );
        }
        if member.meta.is_redirection {
            anyhow::bail!(
                "RAR {phase} failure (RAR redirections cannot be represented in CBZ output): entry={} path={}",
                member.meta.name_lossy(),
                path.display()
            );
        }
        if is_rar_legacy_symlink(&member) {
            // The volume extractor verifies legacy link payloads but doesn't emit them as files.
            continue;
        }

        let name = member
            .decoded_name(legacy_name_encoding)
            .map_err(|error| format_rar_error(path, phase, error))?;
        entries.push(RarEntryMetadata {
            archive_index: entries.len(),
            raw_name: member.meta.name.clone(),
            name: String::from_utf8_lossy(name.as_ref()).into_owned(),
            is_directory: member.meta.is_directory,
            last_modified: rar_last_modified(member.meta.stored_modification_time()),
        });
    }
    Ok(entries)
}

#[cfg(feature = "rar")]
fn is_rar_legacy_symlink(member: &rars::ArchiveMember) -> bool {
    !member.meta.is_directory
        && member.meta.host_os == Some(3)
        && member.meta.file_attr & !0o7777 == 0o120000
}

#[cfg(feature = "rar")]
enum RarVolumeMessage {
    Entry(ArchiveEntry),
    Finished(std::result::Result<(), String>),
}

#[cfg(feature = "rar")]
pub(crate) struct RarVolumeReader {
    receiver: Option<std::sync::mpsc::Receiver<RarVolumeMessage>>,
    worker: Option<std::thread::JoinHandle<()>>,
    cancellation: rars::ReadCancellation,
    finished: bool,
    path: std::path::PathBuf,
}

#[cfg(feature = "rar")]
struct RarVolumeEntryWriter {
    sender: std::sync::mpsc::SyncSender<RarVolumeMessage>,
    entry: Option<ArchiveEntry>,
}

#[cfg(feature = "rar")]
impl Write for RarVolumeEntryWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let Some(entry) = &mut self.entry else {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "RAR volume member was already completed",
            ));
        };
        entry.data.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        let Some(entry) = self.entry.take() else {
            return Ok(());
        };
        self.sender
            .send(RarVolumeMessage::Entry(entry))
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "RAR reader was dropped"))
    }
}

#[cfg(feature = "rar")]
impl RarVolumeReader {
    fn start(
        archives: Vec<rars::Archive>,
        entries: Vec<RarEntryMetadata>,
        path: &Path,
    ) -> Result<Self> {
        // A rendezvous channel prevents extraction from buffering more than one member ahead.
        let (sender, receiver) = std::sync::mpsc::sync_channel(0);
        let cancellation = rars::ReadCancellation::new();
        let worker_cancellation = cancellation.clone();
        let worker_path = path.to_path_buf();
        let mut archives = archives.into_iter();
        let first = archives
            .next()
            .ok_or_else(|| anyhow::anyhow!("RAR open failure (volume set is empty)"))?;

        let worker = std::thread::Builder::new()
            .name("rar-volume-reader".to_owned())
            .spawn(move || {
                let mut entries = entries.into_iter();
                let output_sender = sender.clone();
                let mut open = |meta: &rars::ExtractedEntryMeta| -> rars::Result<Box<dyn Write>> {
                    let Some(entry) = entries.next() else {
                        return Err(rars::Error::InvalidArgument(
                            "RAR extraction returned an unexpected entry",
                        ));
                    };
                    if entry.raw_name != meta.name || entry.is_directory != meta.is_directory {
                        return Err(rars::Error::InvalidArgument(
                            "RAR volume entry metadata order mismatch",
                        ));
                    }

                    let archive_entry = ArchiveEntry {
                        name: entry.name,
                        data: Vec::new(),
                        is_directory: entry.is_directory,
                        last_modified: entry.last_modified,
                    };
                    if archive_entry.is_directory {
                        output_sender
                            .send(RarVolumeMessage::Entry(archive_entry))
                            .map_err(|_| {
                                io::Error::new(io::ErrorKind::BrokenPipe, "RAR reader was dropped")
                            })?;
                        Ok(Box::new(io::sink()))
                    } else {
                        Ok(Box::new(RarVolumeEntryWriter {
                            sender: output_sender.clone(),
                            entry: Some(archive_entry),
                        }))
                    }
                };
                let options = rars::ArchiveReadOptions::new()
                    .with_threads(1)
                    .with_cancellation(&worker_cancellation);
                let extraction = first.extract_with_volumes_and_completion(
                    archives.map(Ok),
                    options,
                    &mut open,
                    |_| {},
                );
                drop(open);
                let result = extraction
                    .map_err(|error| format_rar_error(&worker_path, "read_data", error).to_string())
                    .and_then(|()| {
                        entries.next().map_or(Ok(()), |entry| {
                            Err(format!(
                                "RAR read failure (metadata entry {} was not extracted): path={}",
                                entry.archive_index,
                                worker_path.display()
                            ))
                        })
                    });
                let _ = sender.send(RarVolumeMessage::Finished(result));
            })
            .with_context(|| format!("Failed to start RAR volume reader: {}", path.display()))?;

        Ok(Self {
            receiver: Some(receiver),
            worker: Some(worker),
            cancellation,
            finished: false,
            path: path.to_path_buf(),
        })
    }

    fn next_entry(&mut self) -> Result<Option<ArchiveEntry>> {
        if self.finished {
            return Ok(None);
        }
        let Some(receiver) = &self.receiver else {
            self.finished = true;
            return Ok(None);
        };
        let message = receiver.recv();
        match message {
            Ok(RarVolumeMessage::Entry(entry)) => Ok(Some(entry)),
            Ok(RarVolumeMessage::Finished(result)) => {
                self.finished = true;
                self.join_worker()?;
                result.map(|()| None).map_err(anyhow::Error::msg)
            }
            Err(_) => {
                self.finished = true;
                self.join_worker()?;
                anyhow::bail!(
                    "RAR read failure (volume reader ended without a completion result): path={}",
                    self.path.display()
                )
            }
        }
    }

    fn join_worker(&mut self) -> Result<()> {
        if let Some(worker) = self.worker.take() {
            worker.join().map_err(|_| {
                anyhow::anyhow!(
                    "RAR read failure (volume reader thread panicked): path={}",
                    self.path.display()
                )
            })?;
        }
        Ok(())
    }
}

#[cfg(feature = "rar")]
impl Drop for RarVolumeReader {
    fn drop(&mut self) {
        self.cancellation.cancel();
        self.receiver.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(feature = "rar")]
fn read_rar_archive(path: &Path, phase: &str) -> Result<rars::Archive> {
    rars::ArchiveReader::read_path(path).map_err(|error| format_rar_error(path, phase, error))
}

#[cfg(not(feature = "rar"))]
fn open_rar_reader(path: &Path) -> Result<ArchiveReader> {
    anyhow::bail!(
        "RAR support is disabled; rebuild with the 'rar' feature: {}",
        path.display()
    )
}

#[cfg(feature = "rar")]
fn rar_last_modified(timestamp: Option<rars::StoredTimestamp>) -> Option<zip::DateTime> {
    let (year, month, day, hour, minute, second) = timestamp?.local_calendar_fields()?;
    zip::DateTime::from_date_and_time(year, month, day, hour, minute, second).ok()
}

#[cfg(feature = "rar")]
fn format_rar_error(path: &Path, phase: &str, error: rars::Error) -> anyhow::Error {
    let detail = match error.kind() {
        rars::ErrorKind::PasswordRequired | rars::ErrorKind::BadPassword => {
            "password required or invalid"
        }
        rars::ErrorKind::UnsupportedFormat | rars::ErrorKind::UnsupportedFeature => {
            "unsupported archive format or feature"
        }
        rars::ErrorKind::ChecksumMismatch => "integrity check failed",
        _ => "archive error",
    };
    anyhow::anyhow!(
        "RAR {phase} failure ({detail}): code={}: {error}: path={}",
        error.kind().code(),
        path.display()
    )
}
