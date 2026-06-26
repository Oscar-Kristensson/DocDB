use std::fs;
use std::io::{self, Error, ErrorKind};
use std::path::{Path, PathBuf};

/// The main container of a docdb project
/// 
/// 
pub struct Database {
    path: PathBuf,
    _name: String,
    books: Vec<Book>,
    

}


impl Database {
    pub fn new(path: PathBuf, name: &str, books: Vec<Book>) -> Database {
        Self {
            path,
            _name: name.to_string(), 
            books 
        }

    }

    pub fn generate_folder_structure(&self) -> Result<(), io::Error> {
        println!("POINT! {}", self.path.to_string_lossy());
        match fs::create_dir(&self.path) {
            Ok(_) => {},
            Err(ref e) if e.kind() == ErrorKind::AlreadyExists => { println!("Created folder")}
            Err(e) => {
                eprintln!("Failed to create database folder: {} at {}", e, self.path.to_string_lossy());
                return Err(e);

            }
        };

        // Generate books
        let books_dir: PathBuf = self.path.join("books");

        match fs::create_dir(&books_dir) {
            Ok(_) => {},
            Err(ref e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => {
                eprintln!("Failed to create folder: {} at {}", e, self.path.to_string_lossy());
                return Err(e);

            }
        };
        

        for book in &self.books {
            println!("Book {}", &book.name);
            book.generate_folder_structure(&books_dir)?;
        }





        Ok(())

    }
    
}





pub struct Book {
    name: String,
}


impl Book {
    pub fn new(name: &str) -> Book {
        Self { name: name.to_string() }
    }


    fn generate_folder_structure(&self, books_folder_path: &Path) -> Result<(), Error> {
        let current_book_root = books_folder_path.join(self.name.clone());

        match fs::create_dir(&current_book_root) {
            Ok(_) => {},
            Err(ref e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => {
                eprintln!("Failed to create folder: {}", e);
                return Err(e);

            }
        };

        let chunks_path = current_book_root.join("chunks");

        match fs::create_dir(&chunks_path) {
            Ok(_) => {},
            Err(ref e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => {
                eprintln!("Failed to create folder: {}", e);
                return Err(e);

            }
        };

        Ok(())

    }
}



