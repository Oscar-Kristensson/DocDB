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


    #[test]
    fn load_test_document_test() {
        let data: TestDocumentData = load_test_document("tests/simple.test");

        let parsed = parser::parse(&data.test_data);
        let parsed_string = match parsed {
            Ok(result) => result.to_string(),
            Err(e) => panic!("Error during parsing: \n\t{}", e.message),
        };


        println!("OUT {}", parsed_string);

        
    }

    



    #[test]
    fn it_works() {
        let result = add(2, 2);
        assert_eq!(result, 4);
    }
}
