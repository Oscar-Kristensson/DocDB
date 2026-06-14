pub mod lexer;
pub mod ast;
pub mod parser;

pub fn add(left: u64, right: u64) -> u64 {
    left + right
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io;


    use super::*;

    struct TestDocumentData {
        test_data: String,
        expected_data: String,
    }


    fn load_test_document(path: &str) -> TestDocumentData {
        
        let contents = fs::read_to_string(path);
        println!("Current working dir: {}", std::env::current_dir().unwrap().display());
        match contents {
            Ok(string) => {
                let mut parts_iterator = string.split("#begin expected");
                let test_data = parts_iterator.next().unwrap_or("");
                let expected_data = parts_iterator.next().unwrap_or("");

                println!("Test data: \n{}", test_data);

                TestDocumentData {
                    test_data: String::from(test_data),
                    expected_data: String::from(expected_data),
                }
            },
            Err(e) => panic!("Failed to load test document: {}", e),
        }
    }


    use std::error::Error;

    // Change the helper to return a Result
    fn string_test_document(path: &str, debug_write: bool) -> Result<(), Box<dyn Error>> {
        let data: TestDocumentData = load_test_document(path);

        // If parsing fails, it returns the error early
        let parsed = parser::parse(&data.test_data)
            .map_err(|e| format!("Error during parsing: \n\t{}", e.message))?;
        
        let parsed_string = parsed.to_string();

        if debug_write {
            fs::write("testtestout1.txt", &parsed_string).unwrap();
            fs::write("testtestout2.txt", &parsed_string).unwrap();
        }

        assert_eq!(
            parsed_string.replace("\r\n", "\n"), 
            data.expected_data.replace("\r\n", "\n")
        );

        Ok(())
    }
    
    #[test]
    fn simple_document_test() -> Result<(), Box<dyn Error>> {
        string_test_document("tests/simple.test", false)
    }

    #[test]
    fn speical_tokens_test() -> Result<(), Box<dyn Error>> {
        string_test_document("tests/special_characters.test", true)
    }


    #[test]
    fn it_works() {
        let result = add(2, 2);
        assert_eq!(result, 4);
    }
}
