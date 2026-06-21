use std::fs;
mod pretty_print;
use generators::cgen::CodeGen;
use std::time::Instant;



fn main() {
    pretty_print::heading1("Document DB Compiler");
    pretty_print::heading2("Information");


    println!("Current working dir: {}", std::env::current_dir().unwrap().display());

    let source = match fs::read_to_string("crates/parser/tests/general.test") {
        Ok(res) => res,
        Err(e) => panic!("File loading failed: {}", e)
    };


    let _tokens = match parser::lexer::tokenize(&source) {
        Ok(result) => result,
        Err(e) => {
            eprintln!("An error occured during parsing: {}", e.message);
            panic!("");
        }
    };

    // Markdown test
    pretty_print::heading2("Parsing");

    let start_parsing = Instant::now();

    let document = match parser::parser::parse(&source) {
        Ok(doc) => doc,
        Err(e) => {
            eprintln!("An error occured during parsing: {}", e.message);
            panic!("");
        }
    };




    let parsing_time = start_parsing.elapsed();
    
    
    
    
    pretty_print::heading2("Semantic");

    let document2 = parser::semantic::resolve(document);

    pretty_print::heading2("Generation");

    let start_generation_md = Instant::now();
    let md_string = generators::md::MarkdownGen.generate(&document2);
    fs::write("output.md", md_string).unwrap();
    let generation_time_md = start_generation_md.elapsed();

    
    let start_generation_json = Instant::now();
    let mut generator = generators::json::JsonGen::new();
    let json_string = generator.generate_pretty(&document2);
    
    pretty_print::heading2("File IO");
    fs::write("output.json", json_string).unwrap();
    let generation_time_json = start_generation_json.elapsed();
    
    
    pretty_print::heading2("Benchmarking");
    println!("Parsing: \t \t {} µs \nMarkdown generation:\t {} µs \nJSON generation:\t {} µs", parsing_time.as_nanos()/1000, generation_time_md.as_nanos()/1000, generation_time_json.as_nanos()/1000);







    

    
    

    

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

