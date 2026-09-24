use parser::ast::DocDBError;

use crate::commands::args::{CliError, Command, OptSpec, ParsedCommand};
use std::path::Path;
use std::fs;

use super::super::pretty_print;

pub fn command() -> Command {
    Command::new("compile")
        .about("compile a document database file into a target format")
        .arg(OptSpec::option(
            "format",
            Some('f'),
            "output format (json, html, md) [default: json]",
        ))
        .arg(OptSpec::option("out", Some('o'), "output file path [default: stdout]"))
        .arg(OptSpec::flag("h_katex", Some('k'), "add a script and link to the katex module (html only)"))
        .arg(OptSpec::flag("h_css", None, "add default css (html only)"))
        .arg(OptSpec::flag("h_inline_images", None, "inline images by converting loading from CWD using path and converting to base64 (html only)"))
        .handler(run)
}



enum Source {
    File(parser::registry::ResolvedDocument),
    Book(project::Book),
}

impl Source {
    fn document(&self) -> &parser::registry::ResolvedDocument {
        match self {
            Source::File(doc) => doc,
            Source::Book(book) => book.document(),
        }
    }
}



fn parse_book(path: &Path) -> Result<project::Book, CliError> {
    match project::loader::load_book(path) {
        Ok(b) => Ok(b),
        Err(e) => Err(CliError::new(format!("Error occured during parsing: \n{}", e)))
    }


}

fn parse_file(path: &Path) -> Result<parser::registry::ResolvedDocument, CliError> {


    let source = match fs::read_to_string(path) {
        Ok(res) => res,
        Err(e) => panic!("File loading failed: {}", e)
    };


    pretty_print::heading2("Parsing file");



    let document = match parser::parser::parse(&source) {
        Ok(doc) => doc,
        Err(e) => {
            return Err(CliError { message: format!("An error occured during parsing: {}", e.message) })
        }
    };




    let document = match parser::lower::lower_document(document) {
        Ok(doc) => doc,
        Err(e) => {
            return Err(CliError { message: format!("An error occured during function lowering: {}", e.message) })
        }
    };

    
    Ok(parser::semantic::resolve(document))
 
}




fn run(cmd: &ParsedCommand) -> Result<(), CliError> {
    let path_str = cmd.positional(0).ok_or_else(|| CliError {
        message: "compile requires a file path, e.g. `docdb compile documents/file.db`".into(),
    })?;

    let path = Path::new(path_str);

    if !path.exists() {
        return Err(CliError { message: format!("The provided file path {} does not exist", path_str) })
    }

    let format = cmd.get_option("format").unwrap_or("json");

    if cmd.has_flag("verbose") {
        println!("compiling '{}' -> format '{}'", path_str, format);
    }


    let output_path = cmd.get_option("out");
    
    pretty_print::heading2("Loading file");


    pretty_print::heading2("Generating output");


    let source = if path.is_file() {
        Source::File(parse_file(path)?)
    } else {
        println!("Parsing book {}", path.to_str().unwrap());
        Source::Book(parse_book(path)?)
    };

    let resolved_document: &parser::registry::ResolvedDocument = source.document();


    let mut html_generator: Option<generators::html::HtmlGen> = None;

    let output = match format {
        "json" => {
            let mut generator = generators::json::JsonGen::new();
            generator.generate_pretty(&resolved_document)
        },
        "html" => {
            let mut generator = generators::html::HtmlGen::new(cmd.has_flag("h_inline_images"));
            let res = generator.generate(&resolved_document, cmd.has_flag("h_katex"), cmd.has_flag("h_css"));
            html_generator = Some(generator);
            res
        },
        "md" | "markdown" => {
            generators::md::MarkdownGen.generate(&resolved_document)
        },
        _ => return Err(CliError { message: format!("Invalid format: {}", format) }),
    };


    match output_path {
        Some(path) => {
            match fs::write(format!("{}.{}", path, format), output) {
                Ok(_) => {
                    println!("Wrote output to {}.{}", path, format);
                },
                Err(e) => return Err(CliError { message: e.to_string()})
            };
        }
        // If no path ius specified, print to stdout
        None => {
            println!("Output: \n{}", output);
        }
    };


    if !resolved_document.errors.is_empty() {
        println!("Some errors occured during compilation:");
        resolved_document.print_errors();
    }

    if let Some(ref html_generator) = html_generator {
        html_generator.maybe_print_messages();
    }
    

    

    println!("compiled '{}' as {}", path_str, format);
    Ok(())
}