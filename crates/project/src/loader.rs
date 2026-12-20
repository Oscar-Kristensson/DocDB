use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::generator;
use crate::generator::Difficulty;

// ═════════════════════════════════════════════════════════════════════════════
// Errors
// ═════════════════════════════════════════════════════════════════════════════

/// Everything that can go wrong while loading a project off disk.
///
/// Every variant carries the path it happened at, since "parse error" alone
/// isn't actionable — you need to know which file. `Parse` additionally
/// carries the book name, since by the time a file fails to parse you're
/// already partway through assembling one particular book.
#[derive(Debug)]
pub enum LoaderError {
    /// Reading a single book's directory failed.
    ReadBookDir { path: PathBuf, source: io::Error },

    /// A book does not list any files
    EmptyBook { name: String, path: PathBuf },

    /// Reading a book's `index.json` failed.
    ReadBookIndex { path: PathBuf, source: io::Error },

    /// Parsing a book's `index.json` failed.
    ParseBookIndex {
        path: PathBuf,
        source: serde_json::Error,
    },

    /// Reading a source file's contents failed.
    ReadFile { path: PathBuf, source: io::Error },

    /// A source file failed to parse.
    Parse {
        path: PathBuf,
        book: String,
        source: parser::ast::ParseError,
    },

    /// Reading the project config file failed.
    ReadProjectConfig { path: PathBuf, source: io::Error },

    /// Parsing the project config file failed.
    ParseProjectConfig {
        path: PathBuf,
        source: serde_json::Error,
    },
}

impl fmt::Display for LoaderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoaderError::ReadBookDir { path, source } => write!(
                f,
                "failed to read book directory at {}: {}",
                path.display(),
                source
            ),
            LoaderError::EmptyBook { name, path } => write!(
                f,
                "book '{}' at {} index.json at {} lists no source files",
                name,
                path.display(),
                SOURCE_EXT
            ),
            LoaderError::ReadBookIndex { path, source } => write!(
                f,
                "failed to read index.json at {}: {}",
                path.display(),
                source
            ),
            LoaderError::ParseBookIndex { path, source } => write!(
                f,
                "failed to parse index.json at {}: {}",
                path.display(),
                source
            ),
            LoaderError::ReadFile { path, source } => {
                write!(f, "failed to read file {}: {}", path.display(), source)
            }
            LoaderError::Parse { path, book, source } => write!(
                f,
                "parse error in {} (book '{}'): {}",
                path.display(),
                book,
                source.message
            ),
            LoaderError::ReadProjectConfig { path, source } => write!(
                f,
                "failed to read project config at {}: {}",
                path.display(),
                source
            ),
            LoaderError::ParseProjectConfig { path, source } => write!(
                f,
                "failed to parse project config at {}: {}",
                path.display(),
                source
            ),
        }
    }
}

impl std::error::Error for LoaderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            LoaderError::ReadBookDir { source, .. } => Some(source),
            LoaderError::ReadBookIndex { source, .. } => Some(source),
            LoaderError::ParseBookIndex { source, .. } => Some(source),
            LoaderError::ReadFile { source, .. } => Some(source),
            LoaderError::ReadProjectConfig { source, .. } => Some(source),
            LoaderError::ParseProjectConfig { source, .. } => Some(source),
            LoaderError::EmptyBook { .. } => None,
            LoaderError::Parse { .. } => None,
        }
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// Loading a project from disk
// ═════════════════════════════════════════════════════════════════════════════

/// Source files are matched by this extension when walking a book folder.
const SOURCE_EXT: &str = "kd";

/// Shape of the JSON config file that lives at `project_path/project.config.json`.
#[derive(serde::Deserialize, serde::Serialize)]
pub struct ProjectConfig {
    pub name: String,
    pub books: Vec<String>,
    pub output_path: PathBuf,
}

/// Name of the committed, shared project config.
const CONFIG_FILE: &str = "project.config.json";

/// Name of the optional, per-machine override file (keep it out of git).
const LOCAL_CONFIG_FILE: &str = "local.project.config.json";

/// Shape of `project_path/local.project.config.json`. Every field is optional;
/// a field that is present replaces the value from `project.config.json`.
/// Unknown keys are rejected so a typo like "ouput_path" fails loudly
/// instead of being silently ignored.
#[derive(serde::Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct LocalProjectConfig {
    pub name: Option<String>,
    pub books: Option<Vec<String>>,
    pub output_path: Option<PathBuf>,
}

impl ProjectConfig {
    /// Overrides every field that is set in `local`.
    fn apply_local(&mut self, local: LocalProjectConfig) {
        if let Some(name) = local.name {
            self.name = name;
        }
        if let Some(books) = local.books {
            self.books = books;
        }
        if let Some(output_path) = local.output_path {
            self.output_path = output_path;
        }
    }
}

/// Loads `project.config.json` exactly as committed, with no local overrides.
/// Use this when you intend to write the config back to disk.
pub fn load_base_project_config(project_path: &Path) -> Result<ProjectConfig, LoaderError> {
    let config_path = project_path.join(CONFIG_FILE);
    let config_text =
        fs::read_to_string(&config_path).map_err(|source| LoaderError::ReadProjectConfig {
            path: config_path.clone(),
            source,
        })?;

    serde_json::from_str(&config_text).map_err(|source| LoaderError::ParseProjectConfig {
        path: config_path,
        source,
    })
}

/// Loads `local.project.config.json` if it exists. A missing file is not an
/// error (returns `Ok(None)`); an unreadable or malformed one is.
fn load_local_project_config(
    project_path: &Path,
) -> Result<Option<LocalProjectConfig>, LoaderError> {
    let local_path = project_path.join(LOCAL_CONFIG_FILE);

    let text = match fs::read_to_string(&local_path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(LoaderError::ReadProjectConfig {
                path: local_path,
                source,
            });
        }
    };

    serde_json::from_str(&text)
        .map(Some)
        .map_err(|source| LoaderError::ParseProjectConfig {
            path: local_path,
            source,
        })
}

/// Loads the effective config: `project.config.json` with any
/// `local.project.config.json` overrides applied on top.
pub fn load_project_config(project_path: &Path) -> Result<ProjectConfig, LoaderError> {
    let mut config = load_base_project_config(project_path)?;
    if let Some(local) = load_local_project_config(project_path)? {
        config.apply_local(local);
    }
    Ok(config)
}

/// Reads a project rooted at `project_path` and builds a [`Database`].
///
/// Expected layout:
/// ```text
/// project_path/
/// ├── project.config.json
/// └── books/
///     ├── kemi/
///     │   ├── chunks/
///     │   │   ├── 00-intro.kd
///     │   │   └── 01-setup.kd
///     │   └── index.json
///     └── formulas/
///     └── formulas/
///         └── main.kd
/// ```
///
/// The `project.config.json` file drives which books are loaded and in what order —
/// only the slugs listed under `"books"` are loaded, in the order they appear.
/// Each slug is resolved to `books/<slug>/` relative to `project_path`.
///
/// Returns the first [`LoaderError`] encountered rather than panicking;
/// loading stops at the first failing book/file.
pub fn load_project(project_path: &Path) -> Result<generator::Database, LoaderError> {
    // ── 1. Read & parse project.config.json ─────────────────────────────────────────
    let config = load_project_config(&project_path)?;

    // ── 2. Resolve each book slug to a directory path ─────────────────────────
    let books_dir = project_path.join("books");
    let book_dirs: Vec<PathBuf> = config
        .books
        .iter()
        .map(|slug| books_dir.join(slug))
        .collect();

    // ── 3. Load books (same as before, order is now config-driven) ────────────
    let books: Vec<generator::Book> = book_dirs
        .iter()
        .map(|dir| load_book(dir))
        .collect::<Result<Vec<generator::Book>, LoaderError>>()?;

    Ok(generator::Database::new(
        project_path.to_path_buf(),
        Some(config.output_path),
        &config.name,
        books,
    ))
}

use serde::Deserialize;

#[derive(Debug, Deserialize, serde::Serialize)]
pub struct BookIndex {
    #[allow(dead_code)]
    language: Option<String>,
    #[allow(dead_code)]
    description: Option<String>,
    #[allow(dead_code)]
    course: Option<String>,
    #[allow(dead_code)]
    tags: Option<Vec<String>>,
    authors: Vec<String>,
    difficulty: Option<Difficulty>,
    src: Vec<String>,
}

impl Default for BookIndex {
    fn default() -> Self {
        BookIndex {
            language: None,
            description: None,
            course: None,
            tags: None,
            authors: vec!["Erik Hallén".to_string()],
            difficulty: None,
            src: vec!["chapters/00-intro.kd".to_string()],
        }
    }
}

impl BookIndex {
    pub fn load_index(index_path: &Path) -> Result<BookIndex, LoaderError> {
        let index_contents =
            fs::read_to_string(&index_path).map_err(|source| LoaderError::ReadBookIndex {
                path: index_path.to_path_buf(),
                source,
            })?;

        let index: BookIndex = serde_json::from_str(&index_contents).map_err(|source| {
            LoaderError::ParseBookIndex {
                path: index_path.to_path_buf(),
                source,
            }
        })?;

        Ok(index)
    }

    pub fn src(&self) -> &[String] {
        &self.src
    }
}

/// Loads a single book from a folder: every `.kd` file listed in the
/// index.json file is parsed individually then merged in order and
/// resolved once as a single document.
pub fn load_book(book_dir: &Path) -> Result<generator::Book, LoaderError> {
    let book_name = book_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("untitled")
        .to_string();

    let index_path = book_dir.join("index.json");

    let index = BookIndex::load_index(&index_path)?;

    if index.src.is_empty() {
        return Err(LoaderError::EmptyBook {
            name: book_name,
            path: book_dir.to_path_buf(),
        });
    }

    let source_files: Vec<PathBuf> = index.src.iter().map(|rel| book_dir.join(rel)).collect();

    let documents: Vec<parser::ast::Document> = source_files
        .iter()
        .map(|path| parse_file(path, &book_name))
        .collect::<Result<Vec<_>, LoaderError>>()?;

    let merged = parser::ast::Document::merge_document_array(documents);

    let lowered = match parser::lower::lower_document(merged) {
        Ok(doc) => doc,
        Err(e) => {
            return Err(LoaderError::Parse {
                path: book_dir.to_path_buf(),
                book: book_name,
                source: e,
            });
        }
    };

    let resolved_document = parser::semantic::resolve(lowered);

    let meta = generator::BookMeta {
        language: index.language,
        description: index.description,
        course: index.course,
        tags: index.tags.unwrap_or_default(),
        authors: index.authors,
        difficulty: index.difficulty,
    };

    Ok(generator::Book::new(
        &book_name,
        book_dir.to_path_buf(),
        resolved_document,
        meta,
    ))
}

/// Reads and parses a single source file.
fn parse_file(path: &Path, book_name: &str) -> Result<parser::ast::Document, LoaderError> {
    let source = fs::read_to_string(path).map_err(|source| LoaderError::ReadFile {
        path: path.to_path_buf(),
        source,
    })?;

    parser::parser::parse(&source).map_err(|source| LoaderError::Parse {
        path: path.to_path_buf(),
        book: book_name.to_string(),
        source,
    })
}
