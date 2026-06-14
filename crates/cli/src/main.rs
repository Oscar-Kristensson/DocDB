

fn main() {
    let (a, b) = (2, 3);
    println!("{}={}+{}", parser::add(a, b), a, b);
    let source = "#heading[Hello *world*]\nSee also @intro\n#bold[some _text_]";

    println!("Source:\n  {}\n", source);
    println!("Tokens:");

    let tokens = parser::lexer::tokenize(source);
    
    #[cfg(debug_assertions)]
    parser::lexer::print_tokens(&tokens);

}


#[cfg(test)]
mod tests {
    use super::*;
    /*
    #[test]
    fn it_works() {
        let result = add(2, 3);
        assert_eq!(result, 5);
    }
    */

    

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

