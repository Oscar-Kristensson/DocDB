use parser::ast::DocDBError;

use crate::commands::args::{CliError, Command, OptSpec, ParsedCommand};
use std::fs;
use std::path::Path;
use std::path::PathBuf;

use super::super::pretty_print;

pub fn command() -> Command {
    Command::new("build")
        .about("build a project")
        .arg(OptSpec::option(
            "output",
            Some('o'),
            "override the output in project config",
        ))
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

    // `-o` / `--output` takes precedence over `output_path` in project.config.json.
    let output_override = match cmd.get_option("output") {
        Some("") => {
            return Err(CliError {
                message: "--output must not be an empty path".into(),
            });
        }
        Some(p) => Some(PathBuf::from(p)),
        None => None,
    };
    let database = database.with_output_path(output_override);

    pretty_print::heading2("Generating output");
    match database.generate_folder_structure() {
        Ok(()) => {}
        Err(e) => eprintln!("{}", e),
    }

    println!("Building finished");

    Ok(())
}
