use std::fs;
use std::io;
use std::path::{Path};
use crate::loader;


// ─────────────────────────────────────────────────────────────────────────
// On-disk shapes
// ─────────────────────────────────────────────────────────────────────────




// ─────────────────────────────────────────────────────────────────────────
// Errors
// ─────────────────────────────────────────────────────────────────────────

#[derive(Debug)]
pub enum ProjectError {
    Io(io::Error),
    Json(serde_json::Error),
    BookAlreadyExists(String),
    EmptyBookName,
}

impl std::fmt::Display for ProjectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProjectError::Io(e) => write!(f, "{e}"),
            ProjectError::Json(e) => write!(f, "{e}"),
            ProjectError::BookAlreadyExists(name) => {
                write!(f, "book '{name}' already exists in this project")
            }
            ProjectError::EmptyBookName => write!(f, "book name must not be empty"),
        }
    }
}

impl From<io::Error> for ProjectError {
    fn from(e: io::Error) -> Self {
        ProjectError::Io(e)
    }
}

impl From<serde_json::Error> for ProjectError {
    fn from(e: serde_json::Error) -> Self {
        ProjectError::Json(e)
    }
}




// ─────────────────────────────────────────────────────────────────────────
// ProjectConfig: load / save / mutate
// ─────────────────────────────────────────────────────────────────────────

impl loader::ProjectConfig {
    /// Loads `project.config.json` from inside `project_root`.
    pub fn load(project_root: &Path) -> Result<Self, ProjectError> {
        let config_path = project_root.join("project.config.json");
        let raw = fs::read_to_string(&config_path)?;
        let config = serde_json::from_str(&raw)?;
        Ok(config)
    }

    /// Writes this config back to `project.config.json` inside `project_root`.
    pub fn save(&self, project_root: &Path) -> Result<(), ProjectError> {
        let config_path = project_root.join("project.config.json");
        let json = serde_json::to_string_pretty(self)?;
        fs::write(config_path, json)?;
        Ok(())
    }

    /// Scaffolds a brand-new project on disk (project.config.json + books/<name>/...
    /// for each book) and returns its config. Does not write anything if an
    /// error occurs partway, beyond whatever directories were already made.
    pub fn scaffold(project_path: &Path, name: &str, books: &[String]) -> Result<Self, ProjectError> {
        fs::create_dir_all(project_path)?;
        let books_dir = project_path.join("books");
        fs::create_dir_all(&books_dir)?;

        for book in books {
            scaffold_book(&books_dir, book)?;
        }

        let config = loader::ProjectConfig {
            name: name.to_string(),
            books: books.to_vec(),
            output_path: project_path.join("out").to_path_buf(),
        };
        config.save(project_path)?;

        Ok(config)
    }

    /// Adds a new book to this project: scaffolds its folder under
    /// `project_root/books/<name>/` and records the name in `self.books`.
    /// Does not persist `project.config.json` — call [`ProjectConfig::save`]
    /// afterwards (or use [`ProjectConfig::add_book_and_save`]).
    pub fn add_book(&mut self, project_root: &Path, name: &str) -> Result<(), ProjectError> {
        if name.is_empty() {
            return Err(ProjectError::EmptyBookName);
        }
        if self.books.iter().any(|b| b == name) {
            return Err(ProjectError::BookAlreadyExists(name.to_string()));
        }

        let books_dir = project_root.join("books");
        scaffold_book(&books_dir, name)?;

        self.books.push(name.to_string());
        Ok(())
    }

    /// Convenience wrapper: adds the book, then immediately persists
    /// `project.config.json`. This is what most callers want.
    pub fn add_book_and_save(&mut self, project_root: &Path, name: &str) -> Result<(), ProjectError> {
        self.add_book(project_root, name)?;
        self.save(project_root)
    }
}





// ─────────────────────────────────────────────────────────────────────────
// Book scaffolding
// ─────────────────────────────────────────────────────────────────────────

/// Creates books/<name>/chunks/00-intro.kd and books/<name>/index.json.
/// Leaves existing files alone (idempotent re-runs won't clobber content).
pub fn scaffold_book(books_dir: &Path, name: &str) -> Result<(), ProjectError> {
    let book_dir = books_dir.join(name);
    let chunks_dir = book_dir.join("chapters");
    fs::create_dir_all(&chunks_dir)?;

    let intro_path = chunks_dir.join("00-intro.kd");
    if !intro_path.exists() {
        fs::write(
            &intro_path,
            format!("#h1[{name}]\nWrite your introduction here.\n"),
        )?;
    }

    let index_path = book_dir.join("index.json");
    if !index_path.exists() {
        let index = loader::BookIndex::default();
        let json = serde_json::to_string_pretty(&index)?;
        fs::write(index_path, json)?;
    }

    Ok(())
}