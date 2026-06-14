use std::fs;

use generators::cgen::CodeGen;




fn main() {
    println!("Current working dir: {}", std::env::current_dir().unwrap().display());

    let (a, b) = (2, 3);
    println!("{}={}+{}", parser::add(a, b), a, b);
    let source = "#heading[Hello *world*]\nSee also @intro\n#bold[some _text_]";

    println!("Source:\n  {}\n", source);
    println!("Tokens:");

    let tokens = parser::lexer::tokenize(&source);
    
    #[cfg(debug_assertions)]
    parser::lexer::print_tokens(&tokens);


    

    let source = match fs::read_to_string("crates/parser/tests/simple.test") {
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

    fs::write("output.md", md_string).unwrap();




    

    
    

    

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

