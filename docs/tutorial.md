# DocDB Tutorial
## Project setup
To create a project, navigate the directory where the project should be generated and run

```bash
docdb init-project
```

Answer the questions asked during the setup. (TBD, add information about the different options)

To create a new book, run

```bash
docdb new-book
```

To remove a book, simply delete its folder and remove it from the list of books in project.config.json.

## Building the database
To build the database from the source in the current directory, run the build command:

```bash
docdb build ./
```

The output should be in the output path specified in the project.config.json file. 


## Compile a single file
Sometimes it is handy to compile just a single file for debugging purposes, which can be done using the compile command. Note that some more advanced features might not work when using the compile command.

```bash
docdb compile path/to/file
```