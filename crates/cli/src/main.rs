use std::path::{PathBuf};
mod pretty_print;

mod commands;
use std::process;
use std::fs;


fn main() {
    pretty_print::heading1("docdb");
    println!("Current working dir: {}", std::env::current_dir().unwrap().display());




    let router = commands::Router::new("docdb")
        .arg(commands::OptSpec::flag("verbose", Some('v'), "enable verbose output"))
        .arg(commands::OptSpec::flag(
            "debug",
            Some('d'),
            "print the parsed command and exit, without running it",
        ))
        .command(commands::compile::command())
        .command(commands::build::command())
        .handler(|cmd| {
            match cmd.positionals.first() {
                Some(unknown) => eprintln!("unknown command '{}' — try `docdb --help`", unknown),
                None => eprintln!("no command given — try `docdb --help`"),
            }
            Ok(())
        });
    

    let raw_args = commands::args_from_env();
    if raw_args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{}", router.help());
        return;
    }

    let parsed = match router.parse(&raw_args) {
        Ok(parsed) => parsed,
        Err(e) => {
            eprintln!("error: {}", e);
            process::exit(1);
        }
    };
 
    if parsed.has_flag("debug") {
        println!("{:#?}", parsed);
        return;
    }

    if let Err(e) = router.dispatch(&raw_args) {
        eprintln!("error: {}", e);
        process::exit(1);
    }









    // Temporary test code
    
    

    // setup_project();
    

    

}



fn setup_project() {
    let source = fs::read_to_string("crates/parser/tests/general.test").unwrap();
    

    
    pretty_print::heading2("Parsing file");

    let document = parser::parser::parse(&source).unwrap();


    let resolved_document = parser::semantic::resolve(document);


    let path = PathBuf::from("test/first/");

    let book = project::Book::new("Sammanfattning av Kemi 2", resolved_document);
    let database = project::Database::new(path, "My Test Database", vec![book]);

    match database.generate_folder_structure() {
        Ok(()) => {},
        Err(e) => eprintln!("{}", e), 

    }
}



#[cfg(test)]
mod tests {
  

    #[test]
    fn test_document_parsing() {
        let source = "#h2[Hello World]\nThis is an interesting document with a @referenceID and some #bold[bold text]";

        println!("Tokenizing");
        let tokens = parser::lexer::tokenize(source).unwrap();
        parser::lexer::print_tokens(&tokens);
        
        println!("Whole parse");
        let document = parser::parser::parse(source).unwrap();

        println!("Document: {}", document.to_string());
        

    }
}

