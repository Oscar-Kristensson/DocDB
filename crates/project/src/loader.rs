use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};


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

    /// A book folder contained no `.typ` source files.
    EmptyBook { name: String, path: PathBuf },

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
    ParseProjectConfig { path: PathBuf, source: serde_json::Error },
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
                "book '{}' at {} has no .{} source files",
                name,
                path.display(),
                SOURCE_EXT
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
            LoaderError::ReadFile { source, .. } => Some(source),
            LoaderError::ReadProjectConfig { source, .. } => Some(source),
            LoaderError::ParseProjectConfig { source, .. } => Some(source),
            LoaderError::EmptyBook { .. } => None,
            LoaderError::Parse { .. } => None,
        }
    }
}
// ═════════════════════════════════════════════════════════════════════════════
// Book / Database
// ═════════════════════════════════════════════════════════════════════════════

pub struct Book {
    name: String,
    /// The fully resolved document for this book.
    document: parser::registry::ResolvedDocument,
}

impl Book {
    pub fn new(name: &str, document: parser::registry::ResolvedDocument) -> Book {
        Self {
            name: name.to_string(),
            document,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn document(&self) -> &parser::registry::ResolvedDocument {
        &self.document
    }
}

pub struct Database {
    path: PathBuf,
    _name: String,
    books: Vec<Book>,
}

impl Database {
    pub fn new(path: PathBuf, name: &str, books: Vec<Book>) -> Database {
        Self {
            path,
            _name: name.to_string(),
            books,
        }
    }

    pub fn books(&self) -> &[Book] {
        &self.books
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// Loading a project from disk
// ═════════════════════════════════════════════════════════════════════════════

/// Source files are matched by this extension when walking a book folder.
const SOURCE_EXT: &str = "typ";

/// Shape of the JSON config file that lives at `project_path/project.json`.
#[derive(serde::Deserialize)]
struct ProjectConfig {
    name: String,
    books: Vec<String>,
}

/// Reads a project rooted at `project_path` and builds a [`Database`].
///
/// Expected layout:
/// ```text
/// project_path/
/// ├── project.json
/// └── books/
///     ├── kemi/
///     │   ├── 00-intro.typ
///     │   └── 01-setup.typ
///     └── formulas/
///         └── main.typ
/// ```
///
/// The `project.json` file drives which books are loaded and in what order —
/// only the slugs listed under `"books"` are loaded, in the order they appear.
/// Each slug is resolved to `books/<slug>/` relative to `project_path`.
///
/// Returns the first [`LoaderError`] encountered rather than panicking;
/// loading stops at the first failing book/file.
pub fn load_project(project_path: &Path) -> Result<Database, LoaderError> {
    // ── 1. Read & parse project.json ─────────────────────────────────────────
    let config_path = project_path.join("project.config.json");
    let config_text = fs::read_to_string(&config_path).map_err(|source| {
        LoaderError::ReadProjectConfig {
            path: config_path.clone(),
            source,
        }
    })?;
    let config: ProjectConfig =
        serde_json::from_str(&config_text).map_err(|source| LoaderError::ParseProjectConfig {
            path: config_path.clone(),
            source,
        })?;

    // ── 2. Resolve each book slug to a directory path ─────────────────────────
    let books_dir = project_path.join("books");
    let book_dirs: Vec<PathBuf> = config
        .books
        .iter()
        .map(|slug| books_dir.join(slug))
        .collect();

    // ── 3. Load books (same as before, order is now config-driven) ────────────
    let books: Vec<Book> = book_dirs
        .iter()
        .map(|dir| load_book(dir))
        .collect::<Result<Vec<Book>, LoaderError>>()?;

    Ok(Database::new(project_path.to_path_buf(), &config.name, books))
}








/// Loads a single book from a folder: every `.typ` file in `book_dir`
/// (alphabetical, non-recursive), parsed individually then merged and
/// resolved once as a single document.
fn load_book(book_dir: &Path) -> Result<Book, LoaderError> {
    let book_name = book_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("untitled")
        .to_string();

    let mut source_files: Vec<PathBuf> = fs::read_dir(book_dir)
        .map_err(|source| LoaderError::ReadBookDir {
            path: book_dir.to_path_buf(),
            source,
        })?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.is_file() && p.extension().and_then(|ext| ext.to_str()) == Some(SOURCE_EXT)
        })
        .collect();

    source_files.sort();

    if source_files.is_empty() {
        return Err(LoaderError::EmptyBook {
            name: book_name,
            path: book_dir.to_path_buf(),
        });
    }

    let documents: Vec<parser::ast::Document> = source_files
        .iter()
        .map(|path| parse_file(path, &book_name))
        .collect::<Result<Vec<_>, LoaderError>>()?;

    let merged = parser::ast::Document::merge_document_array(documents);

    let resolved_document = parser::semantic::resolve(merged);

    Ok(Book::new(&book_name, resolved_document))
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