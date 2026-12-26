mod rules;

use gpui::SharedString;
pub use rules::{FileAccept, FileLike, FileRules, format_file_size, relative_path};
use std::{
    fmt,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

/// A selected file whose contents are held in memory.
#[derive(Clone, PartialEq, Eq)]
pub struct InMemoryFile {
    /// Suggested file name.
    pub name: SharedString,
    /// MIME type of the encoded contents.
    pub mime_type: SharedString,
    /// Encoded file contents.
    pub bytes: Arc<[u8]>,
}

impl fmt::Debug for InMemoryFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InMemoryFile")
            .field("name", &self.name)
            .field("mime_type", &self.mime_type)
            .field("size", &self.bytes.len())
            .finish()
    }
}

/// Preferred camera for a capture request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileCapture {
    /// Use the platform's default camera.
    Default,
    /// Prefer the camera facing the user.
    User,
    /// Prefer the camera facing away from the user.
    Environment,
}

static NEXT_MEMORY_FILE: AtomicU64 = AtomicU64::new(0);

/// Metadata for a file selected on the local machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectedFile {
    /// A platform path, or a selection identifier for an in-memory file.
    pub path: PathBuf,
    /// A path relative to the selected directory's parent, when applicable.
    pub relative_path: Option<PathBuf>,
    /// MIME type, empty when unknown.
    pub mime_type: SharedString,
    /// File size in bytes.
    pub size: u64,
}

impl SelectedFile {
    /// Returns the file name as display text.
    #[must_use]
    pub fn name(&self) -> &str {
        self.path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
    }
}

impl FileLike for SelectedFile {
    fn name(&self) -> &str {
        SelectedFile::name(self)
    }
    fn r#type(&self) -> &str {
        &self.mime_type
    }
    fn size(&self) -> u64 {
        self.size
    }
    fn directory_path(&self) -> Option<&Path> {
        self.relative_path.as_deref()
    }
}

/// Why a file was rejected.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FileRejectionReason {
    /// `"file-type"`: it matches nothing in `accept`.
    #[doc(alias = "file-type")]
    FileType,
    /// `"file-too-large"`: it's bigger than `max_size`.
    #[doc(alias = "file-too-large")]
    FileTooLarge,
    /// `"file-too-small"`: it's smaller than `min_size`.
    #[doc(alias = "file-too-small")]
    FileTooSmall,
    /// `"too-many-files"`: more files came than `max_files` allows, or more
    /// than one without `multiple`.
    #[doc(alias = "too-many-files")]
    TooManyFiles,
    /// Any other string, such as one from `validate`, which is its own reason.
    ///
    /// Upstream types the reasons as `FileRejectionReason | (string & {})`.
    /// A Rust enum can't also be any string, so the open half is this variant.
    Other(SharedString),
}

/// A file rejected during selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRejection<F: FileLike = SelectedFile> {
    /// The rejected file.
    pub file: F,
    /// Every reason, in the order they're checked: type, size, `validate`,
    /// then the count.
    pub reasons: Vec<FileRejectionReason>,
}

pub(crate) fn collect_paths(
    paths: Vec<PathBuf>,
    directory: bool,
    dropped: bool,
) -> Vec<Result<SelectedFile, FileRejection>> {
    if dropped
        && directory
        && paths
            .iter()
            .any(|path| std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir()))
    {
        return collect_dropped_folders(paths).into_iter().map(Ok).collect();
    }
    let mut files = Vec::new();
    for path in paths {
        let base = directory.then(|| path.parent().unwrap_or_else(|| Path::new("")).to_owned());
        let mut pending = vec![(path, true)];
        while let Some((path, root)) = pending.pop() {
            match std::fs::symlink_metadata(&path) {
                Ok(metadata) if metadata.is_dir() && directory => match std::fs::read_dir(&path) {
                    Ok(entries) => {
                        let mut children = Vec::new();
                        let mut failed = false;
                        for entry in entries {
                            match entry {
                                Ok(entry) => children.push(entry.path()),
                                Err(_) => failed = true,
                            }
                        }
                        if failed {
                            files.push(Err(inaccessible(path)));
                        }
                        children.sort_unstable();
                        pending.extend(children.into_iter().rev().map(|path| (path, false)));
                    }
                    Err(_) => files.push(Err(inaccessible(path))),
                },
                Ok(metadata) if metadata.is_file() => {
                    files.push(Ok(file_metadata(path, base.as_deref(), metadata.len())))
                }
                Ok(metadata) if metadata.is_symlink() && root => match std::fs::metadata(&path) {
                    Ok(metadata) if metadata.is_file() => {
                        files.push(Ok(file_metadata(path, base.as_deref(), metadata.len())))
                    }
                    _ => files.push(Err(inaccessible(path))),
                },
                _ => files.push(Err(inaccessible(path))),
            }
        }
    }
    files
}

const FOLDER_FILE_LIMIT: usize = 1000;

fn collect_dropped_folders(paths: Vec<PathBuf>) -> Vec<SelectedFile> {
    let mut files = Vec::new();
    for path in paths {
        let base = path.parent().unwrap_or_else(|| Path::new("")).to_owned();
        let mut directories: Vec<std::fs::ReadDir> = Vec::new();
        let mut root = Some(path);
        // Hold one iterator per ancestor. A large sibling set never has to be
        // collected before we can enforce the file limit.
        while files.len() < FOLDER_FILE_LIMIT {
            let is_root = root.is_some();
            let path = if let Some(path) = root.take() {
                path
            } else {
                let Some(directory) = directories.last_mut() else {
                    break;
                };
                match directory.next() {
                    Some(Ok(entry)) => entry.path(),
                    Some(Err(_)) => continue,
                    None => {
                        directories.pop();
                        continue;
                    }
                }
            };
            let Ok(metadata) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if metadata.is_dir() {
                if let Ok(directory) = std::fs::read_dir(&path) {
                    directories.push(directory);
                }
                continue;
            }
            // Do not follow links reached within a drop. They could escape the
            // selected directory or loop back to an ancestor.
            if !is_system_file(&path) {
                let file = if metadata.is_symlink() && is_root {
                    std::fs::metadata(&path).ok()
                } else {
                    Some(metadata)
                };
                if let Some(file) = file.filter(std::fs::Metadata::is_file) {
                    files.push(file_metadata(path, Some(&base), file.len()));
                }
            }
        }
        if files.len() == FOLDER_FILE_LIMIT {
            break;
        }
    }
    files
}

fn is_system_file(path: &Path) -> bool {
    matches!(
        path.file_name().and_then(|name| name.to_str()),
        Some(".DS_Store" | "Thumbs.db" | "desktop.ini")
    )
}

pub(crate) fn in_memory_image(image: gpui::Image) -> (SelectedFile, InMemoryFile) {
    let name = format!("image.{}", image.format.extension());
    let id = NEXT_MEMORY_FILE.fetch_add(1, Ordering::Relaxed);
    let file = SelectedFile {
        path: PathBuf::from(format!(":in-memory-file:{id}")).join(&name),
        relative_path: None,
        mime_type: image.format.mime_type().into(),
        size: image.bytes.len() as u64,
    };
    let bytes = InMemoryFile {
        name: name.into(),
        mime_type: file.mime_type.clone(),
        bytes: image.bytes.into(),
    };
    (file, bytes)
}

pub(crate) fn drag_paths_match(paths: &[PathBuf], accept: Option<&FileAccept>) -> bool {
    let tokens = rules::parse_accept(accept);
    paths.iter().all(|path| {
        let file = file_metadata(path.clone(), None, 0);
        if file.mime_type.is_empty() && tokens.iter().any(|rule| !rule.starts_with('.')) {
            // The path does not give us a MIME type. Check this file after the drop.
            return true;
        }
        rules::accepts(&file, &tokens)
    })
}

fn inaccessible(path: PathBuf) -> FileRejection {
    FileRejection {
        file: file_metadata(path, None, 0),
        reasons: vec![FileRejectionReason::Other("file-unreadable".into())],
    }
}

fn file_metadata(path: PathBuf, base: Option<&Path>, size: u64) -> SelectedFile {
    let extension = path
        .extension()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mime_type = match extension.as_str() {
        "pdf" => "application/pdf",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "txt" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "json" => "application/json",
        "zip" => "application/zip",
        "mp4" => "video/mp4",
        "mp3" => "audio/mpeg",
        _ => "",
    };
    let relative_path = base
        .and_then(|base| path.strip_prefix(base).ok())
        .map(Path::to_owned);
    SelectedFile {
        path,
        relative_path,
        mime_type: mime_type.into(),
        size,
    }
}
