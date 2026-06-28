use parser::ast::DocDBError;

use crate::commands::args::{CliError, Command, OptSpec, ParsedCommand};
use std::path::Path;
use std::fs;
use std::path::{PathBuf};

use super::super::pretty_print;

pub fn command() -> Command {
    Command::new("build")
        .about("build a project")
        .arg(OptSpec::option("out", Some('o'), "output folder path"))
        .handler(run)
}



fn run(cmd: &ParsedCommand) -> Result<(), CliError> {
    let path_str = cmd.positional(0).ok_or_else(|| CliError {
        message: "compile requires a file path, e.g. `docdb build documents/file.db`".into(),
    })?;

    let path = Path::new(path_str);

    if !path.exists() {
        return Err(CliError { message: format!("The provided file path {} does not exist", path_str) })
    }

    let output_path = match cmd.get_option("out") {
        Some(string) => PathBuf::from(string),
        None => return Err(CliError { message: format!("A output path was not given") }),
    };
    
    
    pretty_print::heading2("Loading file");



    let source = match fs::read_to_string(path) {
        Ok(res) => res,
        Err(e) => panic!("File loading failed: {}", e)
    };
    

    
    pretty_print::heading2("Parsing file");

    let document = parser::parser::parse(&source).unwrap();


    let resolved_document = parser::semantic::resolve(document);



    let book = project::Book::new("Sammanfattning av Kemi 2", resolved_document);
    let database = project::Database::new(output_path, "My Test Database", vec![book]);

    match database.generate_folder_structure() {
        Ok(()) => {},
        Err(e) => eprintln!("{}", e), 

    }

    Ok(())
}