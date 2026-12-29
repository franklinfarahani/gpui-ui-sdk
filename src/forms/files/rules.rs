use super::FileRejectionReason;
use crate::number::NumberFormatOptions;
use gpui::SharedString;
use std::path::Path;

/// File metadata read by the checks in `foundation/forms/files.ts`.
#[diagnostic::on_unimplemented(
    message = "file rules need a name, MIME type, and size",
    label = "implement FileLike for this file type"
)]
pub trait FileLike {
    /// Name with its extension.
    fn name(&self) -> &str;
    /// Reported MIME type. Empty when unknown.
    fn r#type(&self) -> &str;
    /// Size in bytes.
    fn size(&self) -> u64;
    /// Path within a selected directory when the platform supplies one.
    fn directory_path(&self) -> Option<&Path> {
        None
    }
}

/// The list of accepted extensions and MIME types.
#[derive(Clone, Debug)]
pub enum FileAccept {
    /// Comma-separated extensions, MIME types, or wildcards.
    Csv(String),
    /// One extension, MIME type, or wildcard per entry.
    List(Vec<String>),
}

impl From<&str> for FileAccept {
    fn from(value: &str) -> Self {
        Self::Csv(value.to_owned())
    }
}

impl From<String> for FileAccept {
    fn from(value: String) -> Self {
        Self::Csv(value)
    }
}

impl From<Vec<String>> for FileAccept {
    fn from(value: Vec<String>) -> Self {
        Self::List(value)
    }
}

pub(super) type FileValidator<F> = Box<dyn Fn(&F, &[F]) -> Option<SharedString>>;

/// Checks a file input runs for every file in a batch.
pub struct FileRules<F: FileLike = super::SelectedFile> {
    /// Accepted extensions, MIME types, or wildcards.
    pub accept: Option<FileAccept>,
    /// Whether to accept several files at once. Only explicit false limits the batch to one.
    pub multiple: Option<bool>,
    /// Maximum number of accepted files.
    #[doc(alias = "maxFiles")]
    pub max_files: Option<usize>,
    /// Largest file size in bytes.
    #[doc(alias = "maxSize")]
    pub max_size: Option<u64>,
    /// Smallest file size in bytes.
    #[doc(alias = "minSize")]
    pub min_size: Option<u64>,
    /// Optional validator that sees the accepted files from this batch.
    pub validate: Option<FileValidator<F>>,
}

impl<F: FileLike> Default for FileRules<F> {
    fn default() -> Self {
        Self {
            accept: None,
            multiple: None,
            max_files: None,
            max_size: None,
            min_size: None,
            validate: None,
        }
    }
}

impl<F: FileLike> std::fmt::Debug for FileRules<F> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileRules")
            .field("accept", &self.accept)
            .field("multiple", &self.multiple)
            .field("max_files", &self.max_files)
            .field("max_size", &self.max_size)
            .field("min_size", &self.min_size)
            .finish_non_exhaustive()
    }
}

pub(super) fn parse_accept(accept: Option<&FileAccept>) -> Vec<String> {
    tokens(match accept {
        Some(FileAccept::Csv(list)) => Box::new(list.split(',')) as Box<dyn Iterator<Item = &str>>,
        Some(FileAccept::List(list)) => Box::new(list.iter().map(String::as_str)),
        None => return Vec::new(),
    })
}

pub(super) fn tokens<'a>(tokens: impl Iterator<Item = &'a str>) -> Vec<String> {
    tokens
        .map(|token| token.trim().to_lowercase())
        .filter(|token| !token.is_empty())
        .collect()
}

fn essence(mime: &str) -> String {
    mime.split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
}

fn type_matches(mime: &str, token: &str) -> bool {
    matches!(token, "*" | "*/*")
        || (!mime.is_empty()
            && token.strip_suffix("/*").map_or(token == mime, |prefix| {
                mime.strip_prefix(prefix)
                    .is_some_and(|rest| rest.starts_with('/'))
            }))
}

pub(super) fn accepts(file: &impl FileLike, tokens: &[String]) -> bool {
    let name = file.name().to_lowercase();
    let mime = essence(file.r#type());
    tokens.is_empty()
        || tokens.iter().any(|token| {
            if token.starts_with('.') {
                name.ends_with(token)
            } else {
                type_matches(&mime, token)
            }
        })
}

pub(super) fn limit(multiple: Option<bool>, max_files: Option<usize>) -> usize {
    let max_files = max_files.unwrap_or(usize::MAX);
    if multiple == Some(false) {
        max_files.min(1)
    } else {
        max_files
    }
}

pub(super) fn rejection_reasons<F: FileLike>(
    file: &F,
    accepted: &[F],
    tokens: &[String],
    limit: usize,
    min_size: Option<u64>,
    max_size: Option<u64>,
    validate: Option<&FileValidator<F>>,
) -> Vec<FileRejectionReason> {
    let mut reasons = Vec::new();
    if !accepts(file, tokens) {
        reasons.push(FileRejectionReason::FileType);
    }
    if max_size.is_some_and(|max| file.size() > max) {
        reasons.push(FileRejectionReason::FileTooLarge);
    }
    if min_size.is_some_and(|min| file.size() < min) {
        reasons.push(FileRejectionReason::FileTooSmall);
    }
    if reasons.is_empty()
        && let Some(reason) = validate.and_then(|validate| validate(file, accepted))
        && !reason.is_empty()
    {
        reasons.push(FileRejectionReason::Other(reason));
    }
    if reasons.is_empty() && accepted.len() >= limit {
        reasons.push(FileRejectionReason::TooManyFiles);
    }
    reasons
}

impl<F: FileLike> FileRules<F> {
    /// Splits a batch into accepted and rejected files, preserving each group's order.
    #[must_use]
    pub fn validate_files(
        &self,
        files: impl IntoIterator<Item = F>,
    ) -> (Vec<F>, Vec<super::FileRejection<F>>) {
        self.validate_candidates(files.into_iter().map(Ok))
    }

    pub(crate) fn validate_candidates(
        &self,
        files: impl IntoIterator<Item = Result<F, super::FileRejection<F>>>,
    ) -> (Vec<F>, Vec<super::FileRejection<F>>) {
        let tokens = parse_accept(self.accept.as_ref());
        let limit = limit(self.multiple, self.max_files);
        let mut accepted = Vec::new();
        let mut rejected = Vec::new();
        for file in files {
            let file = match file {
                Ok(file) => file,
                Err(error) => {
                    rejected.push(error);
                    continue;
                }
            };
            let reasons = rejection_reasons(
                &file,
                &accepted,
                &tokens,
                limit,
                self.min_size,
                self.max_size,
                self.validate.as_ref(),
            );
            if reasons.is_empty() {
                accepted.push(file);
            } else {
                rejected.push(super::FileRejection { file, reasons });
            }
        }
        (accepted, rejected)
    }
}

/// Formats a file size with decimal units, using the supplied locale for digits and unit display.
#[must_use]
#[doc(alias = "formatFileSize")]
pub fn format_file_size(bytes: u64, locale: Option<&str>) -> String {
    let names = ["byte", "kilobyte", "megabyte", "gigabyte", "terabyte"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value.round() >= 1_000. && unit < names.len() - 1 {
        value /= 1_000.;
        unit += 1;
    }
    let digits = usize::from(unit > 0 && value < 10.);
    let options = NumberFormatOptions {
        maximum_fraction_digits: Some(digits),
        ..NumberFormatOptions::new(locale.unwrap_or("en-US"))
    };
    let pattern = size_pattern(&options.locale, unit, value, digits);
    pattern.replace("{}", &options.format(Some(value)))
}

#[derive(serde::Deserialize)]
struct FileSizePatterns {
    patterns: Vec<String>,
    profiles: Vec<[usize; 5]>,
    runs: Vec<Vec<[usize; 2]>>,
    locales: std::collections::HashMap<String, usize>,
}

static SIZE_PATTERNS: std::sync::LazyLock<FileSizePatterns> = std::sync::LazyLock::new(|| {
    serde_json::from_str(include_str!("intl.json")).expect("generated file size patterns")
});

fn size_pattern(locale: &str, unit: usize, value: f64, digits: usize) -> &'static str {
    let locale = locale.to_ascii_lowercase();
    let mut tag = locale.as_str();
    let profile = loop {
        if let Some(profile) = SIZE_PATTERNS.locales.get(tag) {
            break *profile;
        }
        let Some((parent, _)) = tag.rsplit_once('-') else {
            break SIZE_PATTERNS.locales["en-us"];
        };
        tag = parent;
    };
    let index = if digits == 1 && value < 9.95 {
        1_000 + (value * 10.).round() as usize
    } else {
        let rounded = value.round() as usize;
        if rounded >= 1_000 {
            1_100 + rounded % 100
        } else {
            rounded
        }
    };
    let runs = &SIZE_PATTERNS.runs[SIZE_PATTERNS.profiles[profile][unit]];
    &SIZE_PATTERNS.patterns[runs[runs.partition_point(|[end, _]| *end < index)][1]]
}

/// Path within a selected directory, or the file's bare name.
#[must_use]
#[doc(alias = "relativePath")]
pub fn relative_path(file: &impl FileLike) -> &Path {
    file.directory_path()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new(file.name()))
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "forms")))]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, Eq)]
    struct File {
        name: &'static str,
        mime: &'static str,
        bytes: u64,
        dir: Option<&'static str>,
    }

    impl FileLike for File {
        fn name(&self) -> &str {
            self.name
        }
        fn r#type(&self) -> &str {
            self.mime
        }
        fn size(&self) -> u64 {
            self.bytes
        }
        fn directory_path(&self) -> Option<&Path> {
            self.dir.map(Path::new)
        }
    }

    fn file(name: &'static str, mime: &'static str, bytes: u64) -> File {
        File {
            name,
            mime,
            bytes,
            dir: None,
        }
    }

    #[test]
    fn accept_lists_normalize_case_and_ignore_blank_tokens() {
        assert_eq!(
            parse_accept(Some(&" image/*, .PDF ,,".into())),
            ["image/*", ".pdf"]
        );
        assert_eq!(
            parse_accept(Some(&vec!["Image/PNG".into(), " ".into()].into())),
            ["image/png"]
        );
        assert!(parse_accept(None).is_empty());
    }

    #[test]
    fn matches_essences_extensions_and_wildcards() {
        let tokens = parse_accept(Some(&"image/*,application/pdf,.csv".into()));
        for (file, expected) in [
            (file("a.png", "image/png", 10), true),
            (file("a.pdf", "application/pdf", 10), true),
            (file("a.txt", "text/plain", 10), false),
            (file("DATA.CSV", "application/vnd.ms-excel", 10), true),
        ] {
            assert_eq!(accepts(&file, &tokens), expected);
            assert!(accepts(&file, &[]));
            assert!(accepts(&file, &["*/*".into()]));
        }
        assert!(accepts(
            &file("a.csv", "Text/CSV; charset=utf-8", 10),
            &["text/csv".into()]
        ));
        assert!(accepts(&file("a.heic", "", 10), &[".heic".into()]));
        assert!(!accepts(&file("a.heic", "", 10), &["image/*".into()]));
    }

    #[test]
    fn rejects_files_with_all_reasons_in_order() {
        let rules = FileRules {
            accept: Some("image/*".into()),
            min_size: Some(2),
            max_size: Some(100),
            ..FileRules::default()
        };
        let (accepted, rejected) = rules.validate_files([
            file("a.png", "image/png", 5),
            file("b.txt", "text/plain", 500),
            file("c.png", "image/png", 1),
        ]);
        assert_eq!(accepted[0].name, "a.png");
        assert_eq!(rejected[0].file.name, "b.txt");
        assert_eq!(
            rejected[0].reasons,
            [
                FileRejectionReason::FileType,
                FileRejectionReason::FileTooLarge
            ]
        );
        assert_eq!(rejected[1].reasons, [FileRejectionReason::FileTooSmall]);
    }

    #[test]
    fn only_accepted_files_count_toward_the_limit() {
        let rules = FileRules {
            accept: Some("image/*".into()),
            max_files: Some(2),
            ..FileRules::default()
        };
        let (accepted, rejected) = rules.validate_files([
            file("a.txt", "text/plain", 10),
            file("b.png", "image/png", 10),
            file("c.png", "image/png", 10),
            file("d.png", "image/png", 10),
        ]);
        assert_eq!(
            accepted
                .into_iter()
                .map(|file| file.name)
                .collect::<Vec<_>>(),
            ["b.png", "c.png"]
        );
        assert_eq!(rejected[0].reasons, [FileRejectionReason::FileType]);
        assert_eq!(rejected[1].reasons, [FileRejectionReason::TooManyFiles]);
    }

    #[test]
    fn absent_multiple_allows_the_same_batch_as_explicit_true() {
        for (multiple, expected) in [(None, 2), (Some(true), 2), (Some(false), 1)] {
            let rules = FileRules {
                multiple,
                ..FileRules::default()
            };
            let (accepted, rejected) = rules.validate_files([file("a", "", 10), file("b", "", 10)]);
            assert_eq!(accepted.len(), expected);
            assert_eq!(accepted[0].name, "a");
            if multiple == Some(false) {
                assert_eq!(rejected[0].file.name, "b");
                assert_eq!(rejected[0].reasons, [FileRejectionReason::TooManyFiles]);
            } else {
                assert_eq!(accepted[1].name, "b");
                assert!(rejected.is_empty());
            }
        }
    }

    #[test]
    fn single_file_and_zero_capacity_limits() {
        let single = FileRules {
            multiple: Some(false),
            ..FileRules::default()
        };
        let (accepted, rejected) = single.validate_files([file("a", "", 10), file("b", "", 10)]);
        assert_eq!(accepted[0].name, "a");
        assert_eq!(rejected[0].reasons, [FileRejectionReason::TooManyFiles]);
        for multiple in [None, Some(false)] {
            let full = FileRules {
                multiple,
                max_files: Some(0),
                ..FileRules::default()
            };
            let (accepted, rejected) = full.validate_files([file("a", "", 10)]);
            assert!(accepted.is_empty());
            assert_eq!(rejected[0].reasons, [FileRejectionReason::TooManyFiles]);
        }
    }

    #[test]
    fn custom_validation_sees_the_batch_and_runs_after_type_and_size() {
        let rules = FileRules {
            accept: Some(".png".into()),
            validate: Some(Box::new(|candidate: &File, accepted: &[File]| {
                assert_ne!(candidate.name, "x.txt");
                accepted
                    .iter()
                    .any(|existing| existing.name == candidate.name)
                    .then(|| "duplicate".into())
            })),
            ..FileRules::default()
        };
        let (accepted, rejected) = rules.validate_files([
            file("a.png", "", 10),
            file("a.png", "", 10),
            file("b.png", "", 10),
            file("x.txt", "", 10),
        ]);
        assert_eq!(accepted.len(), 2);
        assert_eq!(
            rejected[0].reasons,
            [FileRejectionReason::Other("duplicate".into())]
        );
        assert_eq!(rejected[1].reasons, [FileRejectionReason::FileType]);
    }

    #[test]
    fn file_size_uses_decimal_units_and_promotes_at_the_rounded_boundary() {
        for (bytes, expected) in [
            (512, "512 bytes"),
            (1, "1 byte"),
            (1536, "1.5 kB"),
            (25_000_000, "25 MB"),
            (999_999, "1 MB"),
            (999_600_000, "1 GB"),
            (999_400, "999 kB"),
        ] {
            assert_eq!(format_file_size(bytes, Some("en-US")), expected);
        }
        assert_eq!(format_file_size(1536, Some("de-DE")), "1,5 kB");
        assert_eq!(format_file_size(1, Some("fr-FR")), "1 octet");
        assert_eq!(format_file_size(1, Some("zh-CN")), "1字节");
        assert_eq!(format_file_size(1, Some("ar-EG")), "١ بايت");
        assert_eq!(format_file_size(25_000_000, Some("ar-EG")), "٢٥ م.ب");
    }

    #[test]
    fn relative_paths_fall_back_to_the_filename() {
        let mut file = file("a.jpg", "image/jpeg", 10);
        assert_eq!(relative_path(&file), Path::new("a.jpg"));
        file.dir = Some("photos/2026/a.jpg");
        assert_eq!(relative_path(&file), Path::new("photos/2026/a.jpg"));
    }
}
