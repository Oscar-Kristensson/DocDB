use parser::ast::DocDBError;
use project::loader::LoaderError;

use crate::commands::args::{CliError, Command, OptSpec, ParsedCommand};
use std::path::Path;
use std::fs::{self, File};
use std::path::{PathBuf};

use super::super::pretty_print;

pub fn command() -> Command {
    Command::new("info")
        .about("returns information about a project, book or file, syntax: docdb info path/to/project")
        .handler(run)
}



use std::ops::{Add, AddAssign};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct FileStats {
    characters: u64,
    spaces: u64,
    words: u64,
}

impl FileStats {
    pub fn empty() -> FileStats {
        FileStats {characters: 0, spaces: 0, words: 0}
    }

    pub fn get_printable_string(&self) -> String {
        format!("Characters: {}\nSpaces: {}\nWords: {}\n", &self.characters, &self.spaces, &self.words)
    }
}

impl Add for FileStats {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        FileStats {
            characters: self.characters + rhs.characters,
            spaces: self.spaces + rhs.spaces,
            words: self.words + rhs.words,
        }
    }
}

impl AddAssign for FileStats {
    fn add_assign(&mut self, rhs: Self) {
        self.characters += rhs.characters;
        self.spaces += rhs.spaces;
        self.words += rhs.words;
    }
}

fn get_file_info(source: &str) -> FileStats {
    let mut characters = 0;
    let mut spaces = 0;

    for c in source.chars() {
        characters += 1;
        if c.is_whitespace() {
            spaces += 1;
        }
    }

    let words = source.split_whitespace().count() as u64;

    FileStats {
        characters,
        spaces,
        words,
    }
}

fn get_book_info(path: &Path) -> Result<FileStats, LoaderError> {
    let index_path = path.join("index.json");

    let index = project::loader::BookIndex::load_index(&index_path)?;

    let mut stats = FileStats::empty();


    for source_path in index.src() {
        let source = fs::read_to_string(path.join(source_path)).map_err(|source| LoaderError::ReadFile {
            path: path.to_path_buf(),
            source,
        })?;

        stats += get_file_info(&source);

    }

    Ok(stats)
}




fn run(cmd: &ParsedCommand) -> Result<(), CliError> {
    let path_str = cmd.positional(0).ok_or_else(|| CliError {
        message: "info requires a project path, e.g. `docdb info path/to/project`".into(),
    })?;

    let path = Path::new(path_str);

    if !path.exists() {
        return Err(CliError {
            message: format!("the provided project path '{}' does not exist", path_str),
        });
    }

    pretty_print::heading2("Loading project");

    let book_stats = get_book_info(&path)
        .map_err(|e| CliError::new(format!("Error occured when getting book info: {}", e)))?;
    println!("Book stats: \n {}", book_stats.get_printable_string());    

    println!("Building finished");

    Ok(())
}