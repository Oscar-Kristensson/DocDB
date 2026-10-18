use parser::ast::DocDBError;

use crate::commands::args::{CliError, Command, OptSpec, ParsedCommand};
use std::path::Path;
use std::fs;
use std::path::{PathBuf};

use super::super::pretty_print;

pub fn command() -> Command {
    Command::new("build")
        .about("build a project")
        .handler(run)
}



fn run(cmd: &ParsedCommand) -> Result<(), CliError> {
    let path_str = cmd.positional(0).ok_or_else(|| CliError {
        message: "compile requires a project path, e.g. `docdb build path/to/project`".into(),
    })?;

    let path = Path::new(path_str);

    if !path.exists() {
        return Err(CliError {
            message: format!("the provided project path '{}' does not exist", path_str),
        });
    }

    pretty_print::heading2("Loading project");

    let database = project::loader::load_project(path).map_err(|e| CliError {
        message: format!("failed to load project: {}", e),
    })?;

    pretty_print::heading2("Generating output");
    match database.generate_folder_structure() {
        Ok(()) => {}
        Err(e) => eprintln!("{}", e),
    }

    println!("Building finished");

    Ok(())
}