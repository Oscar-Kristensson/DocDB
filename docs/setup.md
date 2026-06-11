

# Project setup
## Prerequisites
Install 
```
cargo install wasm-pack
```



Create projects
```
cargo new --lib crates/core
cargo new --lib crates/wasm
cargo new --bin crates/cli
```

Set up web
```
npm create vite@latest
```


# Development
## The CLI
Run the CLI with the following command
```
cargo run  (cargo run -p cli ?)
```


## The webapp
Run the following command from the /web folder
```
npm run dev
```