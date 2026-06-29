use crate::commands::args::{CliError, Command, OptSpec, ParsedCommand};
use std::path::Path;
use std::fs;





pub fn command() -> Command {
    Command::new("debug")
        .about("compile a document database file into a target format")
        .arg(OptSpec::option(
            "operation",
            Some('o'),
            "the type of debugging done (tokenize)",
        ))
        .arg(OptSpec::option("out", Some('o'), "output file path [default: stdout]"))
        .handler(run_debug)
}


fn run_debug(cmd: &ParsedCommand) -> Result<(), CliError> {
    let path_str = cmd.positional(0).ok_or_else(|| CliError {
        message: "compile requires a file path, e.g. `docdb compile documents/file.db`".into(),
    })?;

    let path = Path::new(path_str);

    let source = match fs::read_to_string(path) {
        Ok(res) => res,
        Err(e) => return Err(CliError { message: format!("File loading at {} failed: {} ", path_str, e) })
    };


    let tokens = match parser::lexer::tokenize(&source) {
        Ok(result) => result,
        Err(error) => return Err(CliError { message: format!("An error occured during tokenization: {}", error.message) })
    };

    parser::lexer::print_tokens(&tokens);

    Ok(())


}