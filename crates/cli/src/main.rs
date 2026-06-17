use std::fs;

use generators::cgen::CodeGen;




fn main() {
    println!("Current working dir: {}", std::env::current_dir().unwrap().display());

    let source = match fs::read_to_string("crates/parser/tests/escapeChar.test") {
        Ok(res) => res,
        Err(e) => panic!("File loading failed: {}", e)
    };

    // Markdown test
    let document = match parser::parser::parse(&source) {
        Ok(doc) => doc,
        Err(e) => {
            eprintln!("An error occured during parsing: {}", e.message);
            panic!("");
        }
    };


    let md_string = generators::md::MarkdownGen.generate(&document);
    let json_string = generators::json::JsonGen.generate(&document);

    fs::write("output.md", md_string).unwrap();
    fs::write("output.json", json_string).unwrap();




    

    
    

    

}


#[cfg(test)]
mod tests {
  

    #[test]
    fn test_document_parsing() {
        let source = "#h2[Hello World]\nThis is an interesting document with a @referenceID and some #bold[bold text]";

        println!("Tokenizing");
        let tokens = parser::lexer::tokenize(source);
        parser::lexer::print_tokens(&tokens);
        
        println!("Whole parse");
        let document = parser::parser::parse(source).unwrap();

        println!("Document: {}", document.to_string());
        

    }
}

