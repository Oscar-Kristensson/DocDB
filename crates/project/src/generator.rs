use std::collections::HashMap;
use std::fs;
use std::io::{self, Error, ErrorKind};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{self, Value, json};
use sha2::{Digest, Sha256};

use crate::assets::AssetStore;

// ── Tunables ──────────────────────────────────────────────────────────────────

/// How many top-level blocks go into each chunk file.
const CHUNK_SIZE: usize = 80; // 80 chunks makes sure that chunks (at least in testing) stay below 64 kB

/// Manifest schema version — bump when the on-disk format changes.
const MANIFEST_VERSION: &str = "0.2.0";

// ── On-disk JSON shapes ───────────────────────────────────────────────────────

#[derive(Serialize)]
struct Manifest<'a> {
    version: &'static str,
    generated_at: String, // RFC 3339 timestamp
    books: Vec<BookEntry<'a>>,
}

#[derive(Serialize)]
struct BookEntry<'a> {
    name: &'a str,
    chunk_count: usize,
    course_name: Option<&'a str>,
}

/// `index/symbols.json`  –  label → NodeId string
type SymbolIndex = HashMap<String, String>;

/// `index/backlinks.json`  –  NodeId string → [NodeId string, …]
type BacklinkIndex = HashMap<String, Vec<String>>;

// ── Database ──────────────────────────────────────────────────────────────────

/// The main container of a docdb project.
pub struct Database {
    root_path: PathBuf,
    output_path: Option<PathBuf>,
    _name: String,
    books: Vec<Book>,
    /// Ignore the asset cache and re-hash every image.
    force_assets: bool,
}

impl Database {
    pub fn new(
        root_path: PathBuf,
        output_path: Option<PathBuf>,
        name: &str,
        books: Vec<Book>,
    ) -> Database {
        Self {
            root_path,
            output_path: output_path,
            _name: name.to_string(),
            books,
            force_assets: false,
        }
    }

    /// When `true`, the image cache is ignored and every source image is
    /// re-read and re-hashed. Use if you suspect a stale cache.
    pub fn with_force_assets(mut self, force: bool) -> Self {
        self.force_assets = force;
        self
    }

    /// Overrides the output path from `project.config.json`. Passing `None`
    /// leaves the configured path untouched, so callers can forward an
    /// optional CLI value without branching.
    ///
    /// Relative paths resolve against the process's current working
    /// directory, since they are handed to `std::fs` as they are.
    pub fn with_output_path(mut self, output_path: Option<PathBuf>) -> Self {
        if let Some(path) = output_path {
            self.output_path = Some(path);
        }
        self
    }

    pub fn books(&self) -> &[Book] {
        &self.books
    }

    pub fn root_path(&self) -> &Path {
        &self.root_path
    }

    // ── Public entry point ────────────────────────────────────────────────────

    /// Creates the full folder/file structure on disk.
    ///
    /// Layout produced:
    /// ```md
    /// <root>/
    ///   manifest.json
    ///   index/
    ///     symbols.json
    ///     backlinks.json
    ///   assets/
    ///     .cache.json          (source size+mtime -> asset, skips re-hashing)
    ///     img-<sha256>.<ext>
    ///   books/
    ///     <book-name>/
    ///       chunks/
    ///         chunk0.json
    ///         chunk1.json
    ///         …
    /// ```
    pub fn generate_folder_structure(&self) -> Result<(), io::Error> {
        let output_path = match &self.output_path {
            Some(path) => path,
            None => {
                return Err(io::Error::new(
                    ErrorKind::InvalidInput,
                    "The database must have a output path inorder to be able to generate the folder structure",
                ));
            }
        };

        // Root directory
        create_dir_ok(&output_path)?;

        // books/
        let books_dir = output_path.join("books");
        create_dir_ok(&books_dir)?;

        // index/
        let index_dir = output_path.join("index");
        create_dir_ok(&index_dir)?;

        // assets/ — content-addressed images shared by every book
        let mut assets = AssetStore::open(
            &output_path.join(crate::assets::ASSETS_DIR_NAME),
            &self.root_path,
            self.force_assets,
        )?;

        // Per-book passes — collect symbol/backlink data while we're at it
        let mut symbols: SymbolIndex = HashMap::new();
        let mut backlinks: BacklinkIndex = HashMap::new();

        for book in &self.books {
            book.generate_folder_structure(&books_dir)?;
            assets.begin_book(book.name());
            let filenames = book.write_chunks(&books_dir, &mut assets)?;
            book.generate_index(&books_dir, filenames, assets.book_assets())?;
            book.collect_index_data(&mut symbols, &mut backlinks);
        }

        // Sweep unreferenced images, save the cache, and fail (listing every
        // problem image at once) if any image couldn't be processed.
        let asset_result = assets.finish();

        // index/symbols.json
        write_pretty_json(&index_dir.join("symbols.json"), &symbols)?;

        // index/backlinks.json
        write_pretty_json(&index_dir.join("backlinks.json"), &backlinks)?;

        // manifest.json
        self.write_manifest()?;

        match asset_result {
            Ok(stats) => println!("{stats}"),
            Err(e) => eprintln!("warning: {e}"),
        }

        Ok(())
    }

    // ── Private helpers ───────────────────────────────────────────────────────

    fn write_manifest(&self) -> Result<(), io::Error> {
        let output_path = match &self.output_path {
            Some(path) => path,
            None => {
                return Err(io::Error::new(
                    ErrorKind::InvalidInput,
                    "The database must have a output path inorder to be able to generate the folder structure",
                ));
            }
        };

        let books: Vec<BookEntry> = self
            .books
            .iter()
            .map(|b| BookEntry {
                name: b.name.as_str(),
                chunk_count: chunk_count(b.document.body.len(), CHUNK_SIZE),

                // Write this clearer + consider borrowing
                course_name: b.meta.course.as_deref(),
            })
            .collect();

        let manifest = Manifest {
            version: MANIFEST_VERSION,
            generated_at: now_rfc3339(),
            books,
        };

        write_pretty_json(&output_path.join("manifest.json"), &manifest)
    }
}

// ── Book ──────────────────────────────────────────────────────────────────────
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Difficulty {
    Bachelor,
    Master,
}

#[derive(Debug, Clone, Serialize)]
pub struct BookMeta {
    pub language: Option<String>,
    pub description: Option<String>,
    pub course: Option<String>,
    pub tags: Vec<String>, // default empty rather than Option, simpler downstream
    pub authors: Vec<String>,
    pub difficulty: Option<Difficulty>,
}

pub struct Book {
    name: String,
    /// The book's directory in the source project. Relative image `src`s are
    /// resolved against it.
    source_dir: PathBuf,
    meta: BookMeta,
    /// The fully resolved document for this book.
    document: parser::registry::ResolvedDocument,
}

impl Book {
    pub fn new(
        name: &str,
        source_dir: PathBuf,
        document: parser::registry::ResolvedDocument,
        meta: BookMeta,
    ) -> Book {
        Self {
            name: name.to_string(),
            source_dir,
            document,
            meta,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn document(&self) -> &parser::registry::ResolvedDocument {
        &self.document
    }

    // ── Folder skeleton ───────────────────────────────────────────────────────

    fn generate_folder_structure(&self, books_folder_path: &Path) -> Result<(), Error> {
        let book_root = books_folder_path.join(&self.name);
        create_dir_ok(&book_root)?;

        let chunks_path = book_root.join("chunks");
        create_dir_ok(&chunks_path)?;

        Ok(())
    }

    /// Writes this book's `index.json` — the one place its symbol table
    /// lives, instead of duplicated into every chunk.
    ///
    /// Chunks (`write_chunks`) carry only `index` + `blocks`; cross-chunk
    /// `@label` resolution depends on the *whole* book's symbol table, which
    /// is meaningless scoped to a single chunk's blocks. So it's hoisted out
    /// to one shared file per book instead.
    fn generate_index(
        &self,
        books_folder_path: &Path,
        chunks: Vec<String>,
        assets: Vec<String>,
    ) -> Result<(), Error> {
        let symbol_table: Value = self
            .document
            .symbol_table
            .iter()
            .map(|(label, id)| (label.0.clone(), json!(id.0)))
            .collect();

        let outline: Vec<Value> = parser::outline::build_outline(&self.document.body)
            .into_iter()
            .map(|e| {
                let chunk = e.block / CHUNK_SIZE;
                json!({
                    "level": e.level,
                    "title": e.title,
                    "id":    e.id,
                    "chunk": chunk,
                    "file":  &chunks[chunk],
                })
            })
            .collect();

        let mut index = json!({
            "name":          self.name,
            "symbol_table":  symbol_table,
            "chunks": chunks,
            // NOTE: Why is this needed? Consider removing.
            // Asset file names under <root>/assets/ used by this book, so
            // "save for offline" doesn't have to walk every block.
            "assets": assets,
            "outline": outline,
        });

        // Merge meta's fields (language, description, course, tags) into the top level.
        if let Value::Object(base) = &mut index {
            if let Ok(Value::Object(meta_obj)) = serde_json::to_value(&self.meta) {
                base.extend(meta_obj);
            }
        }

        let index_path = books_folder_path.join(&self.name).join("index.json");

        write_pretty_json(&index_path, &index).map_err(|e| Error::new(ErrorKind::InvalidData, e))
    }

    // ── Chunk serialisation ───────────────────────────────────────────────────

    /// Splits `document.body` into fixed-size windows and writes each window
    /// as `chunk<N>.json` inside `<books_dir>/<name>/chunks/`.
    ///
    /// Each chunk is serialised by constructing a temporary [`parser::registry::ResolvedDocument`]
    /// view over the window's blocks and delegating to [`JsonGen`], so the
    /// chunk format is identical to what the viewer receives for a full document —
    /// the same `{ blocks, symbol_table }` envelope, just scoped to this slice.
    /// A `book` and `index` field are added as an outer envelope so readers can
    /// identify the chunk's position without parsing the filename.
    fn write_chunks(
        &self,
        books_folder_path: &Path,
        assets: &mut AssetStore,
    ) -> Result<Vec<String>, io::Error> {
        let chunks_dir = books_folder_path.join(&self.name).join("chunks");

        self.clean_chunks(books_folder_path)?;

        let body = &self.document.body;
        let mut generator = generators::json::JsonGen::new();

        let mut filenames: Vec<String> = Vec::new();

        for (i, window) in body.chunks(CHUNK_SIZE).enumerate() {
            // Build a lightweight parser::registry::ResolvedDocument view for this window.
            // symbol_table is shared from the parent — every label defined
            // anywhere in the book is available so cross-chunk refs resolve.
            let mut window_doc = parser::registry::ResolvedDocument {
                body: window.to_vec(),
                symbol_table: std::collections::HashMap::new(),
                errors: vec![],
            };

            // Rewrite image srcs on this chunk's *copy* of the blocks, so
            // `self.document` stays untouched for other output targets.
            assets.rewrite_blocks(&self.source_dir, &mut window_doc.body);
            println!("Rewrote block {} {}", self.name, i,);

            // JsonGen produces { blocks, symbol_table } — wrap it with the
            // chunk envelope fields the DB layer needs.
            let inner: Value = serde_json::from_str(&generator.generate_compact(&window_doc))
                .map_err(|e| Error::new(ErrorKind::InvalidData, e))?;

            let chunk = json!({
                "index":        i,
                "blocks":       inner["blocks"],
            });

            // 1. Format the JSON payload into a string (or pretty string)
            let json_string = serde_json::to_string_pretty(&chunk)
                .map_err(|e| Error::new(ErrorKind::InvalidData, e))?;

            // 2. Compute the SHA-256 hash of the JSON content
            let mut hasher = Sha256::new();
            hasher.update(json_string.as_bytes());
            let hash_result = hasher.finalize();
            let hash_hex = format!("{:x}", hash_result);

            // 3. Name the file using the hash (e.g., `<hash>.json`)
            let filename = format!("chunk-{}.json", hash_hex);

            // Write the formatted JSON to disk
            std::fs::write(chunks_dir.join(&filename), json_string)?;
            filenames.push(filename);
        }

        Ok(filenames)
    }

    /// Removes all existing chunk files for this book before regeneration.
    ///
    /// Chunk count can shrink between runs (e.g. content removed), which would
    /// otherwise leave stale `chunk_N.json` files on disk that `chunk_count` in
    /// `index.json` no longer accounts for. Clearing the directory first avoids
    /// reasoning about which old chunks to remove individually — every run starts
    /// from a clean slate.
    fn clean_chunks(&self, books_folder_path: &Path) -> Result<(), Error> {
        let chunks_dir = books_folder_path.join(&self.name).join("chunks");

        if chunks_dir.exists() {
            fs::remove_dir_all(&chunks_dir).map_err(|e| Error::new(ErrorKind::InvalidData, e))?;
        }

        fs::create_dir_all(&chunks_dir).map_err(|e| Error::new(ErrorKind::InvalidData, e))?;

        Ok(())
    }

    // ── Index contribution ────────────────────────────────────────────────────

    /// Merges this book's symbol table and reference graph into the corpus-wide
    /// `symbols` and `backlinks` maps.
    fn collect_index_data(&self, symbols: &mut SymbolIndex, backlinks: &mut BacklinkIndex) {
        // symbols: label → NodeId
        for (label, node_id) in &self.document.symbol_table {
            symbols.insert(label.0.clone(), node_id.0.clone());
        }

        // backlinks: walk the AST and record every @ref
        let mut collector = BacklinkCollector {
            current_node: None,
            backlinks,
        };
        collector.walk_blocks(&self.document.body);
    }
}

// ── Backlink collection ───────────────────────────────────────────────────────

/// Walks the AST and populates `backlinks[target] += [source]` for every
/// resolved `Ref` node encountered.
struct BacklinkCollector<'a> {
    /// The NodeId of the "current" referenceable node we are inside, if any.
    current_node: Option<String>,
    backlinks: &'a mut BacklinkIndex,
}

impl<'a> BacklinkCollector<'a> {
    fn walk_blocks(&mut self, blocks: &[parser::ast::Block]) {
        for block in blocks {
            self.walk_block(block);
        }
    }

    fn walk_block(&mut self, block: &parser::ast::Block) {
        match block {
            parser::ast::Block::Heading(h) => {
                // A heading with an id becomes the "current" referenceable scope
                let prev = self.current_node.clone();
                if let Some(id) = &h.id {
                    self.current_node = Some(id.0.clone());
                }
                self.walk_inlines(&h.body);
                self.current_node = prev;
            }
            parser::ast::Block::Paragraph(inlines) => {
                self.walk_inlines(inlines);
            }

            parser::ast::Block::List(list) => {
                for item in &list.items {
                    self.walk_blocks(item);
                }
            }

            parser::ast::Block::Table(table) => {
                for row in &table.rows {
                    for cell in row {
                        self.walk_blocks(cell);
                    }
                }
            }

            parser::ast::Block::FuncCall(fc) => {
                let prev = self.current_node.clone();
                if let Some(id) = &fc.id {
                    self.current_node = Some(id.0.clone());
                }
                if let Some(bodies) = &fc.bodies {
                    for body in bodies {
                        self.walk_blocks(body);
                    }
                }
                self.current_node = prev;
            }
            parser::ast::Block::BlockMath(math) => {
                let prev = self.current_node.clone();
                if let Some(id) = &math.id {
                    self.current_node = Some(id.0.clone());
                }
                // Math has no children to recurse into
                self.current_node = prev;
            }

            parser::ast::Block::Image(img) => {
                let prev = self.current_node.clone();
                if let Some(id) = &img.id {
                    self.current_node = Some(id.0.clone());
                }
                self.current_node = prev;
            }

            // Environments (theorem, definition, ...) share EnvCommon, so one arm
            // covers all of them. Unlike Math/Image, their body is a real Vec<Block>,
            // so we must recurse into it. Otherwise a @ref inside an environment
            // (e.g. "as shown in @earlier-lemma") would be silently dropped from the
            // backlink graph. The environment's own id becomes the current scope, so
            // the backlink's source is the environment rather than whatever
            // enclosed it.
            parser::ast::Block::EnvCommon(env) => {
                let prev = self.current_node.clone();
                if let Some(id) = &env.id {
                    self.current_node = Some(id.0.clone());
                }

                if let parser::ast::EnvType::Proof(parser::ast::Proof { of: Some(r) }) = &env.t {
                    if let (Some(target), Some(src)) = (&r.resolved, &env.id) {
                        self.backlinks
                            .entry(target.0.clone())
                            .or_default()
                            .push(src.0.clone());
                    }
                }
                self.walk_blocks(&env.body);
                self.current_node = prev;
            }

            // Same reasoning as Theorem: Definition's body is a Vec<Block>,
            // not an empty leaf like Math/Image, so it needs the recursive
            // walk_blocks call, not just scope bookkeeping.
            parser::ast::Block::Note(note) => {
                let prev = self.current_node.clone();
                self.walk_blocks(&note.body);
                self.current_node = prev;
            }

            parser::ast::Block::CodeBlock(_) | parser::ast::Block::Plot(_) => {} // no refs inside code or plot (at least yet)
        }
    }

    fn walk_inlines(&mut self, inlines: &[parser::ast::Inline]) {
        for inline in inlines {
            self.walk_inline(inline);
        }
    }

    fn walk_inline(&mut self, inline: &parser::ast::Inline) {
        match inline {
            parser::ast::Inline::Ref(r) => {
                if let Some(target_id) = &r.resolved {
                    if let Some(source_id) = &self.current_node {
                        self.backlinks
                            .entry(target_id.0.clone())
                            .or_default()
                            .push(source_id.clone());
                    }
                }
            }
            parser::ast::Inline::Bold(inner) | parser::ast::Inline::Italic(inner) => {
                self.walk_inlines(inner);
            }
            parser::ast::Inline::FuncCall(fc) => {
                if let Some(bodies) = &fc.bodies {
                    for body in bodies {
                        self.walk_blocks(body);
                    }
                }
            }

            // Leaf nodes — nothing to recurse
            parser::ast::Inline::Text(_)
            | parser::ast::Inline::Code(_)
            | parser::ast::Inline::Concept(_)
            | parser::ast::Inline::InlineMath(_) => {}
        }
    }
}

// ── Utility functions ─────────────────────────────────────────────────────────

/// `create_dir` that treats `AlreadyExists` as success.
fn create_dir_ok(path: &Path) -> Result<(), io::Error> {
    match fs::create_dir(path) {
        Ok(_) => Ok(()),
        Err(ref e) if e.kind() == ErrorKind::AlreadyExists => Ok(()),
        Err(e) => {
            eprintln!("Failed to create directory {}: {}", path.display(), e);
            Err(e)
        }
    }
}

/// Serialise `value` as pretty-printed JSON and write it to `path`.
fn write_pretty_json<T: Serialize>(path: &Path, value: &T) -> Result<(), io::Error> {
    let json =
        serde_json::to_string_pretty(value).map_err(|e| Error::new(ErrorKind::InvalidData, e))?;
    fs::write(path, json)
}

/// How many chunks does a body of `total` blocks produce at `size` per chunk?
fn chunk_count(total: usize, size: usize) -> usize {
    if total == 0 {
        0
    } else {
        (total + size - 1) / size
    }
}

/// Returns the current UTC time in RFC 3339 format without pulling in `chrono`.
/// Falls back to a static string on exotic platforms where `SystemTime` fails.
fn now_rfc3339() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};

    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    // Manual conversion — avoids a chrono/time dependency for a single call.
    // Accurate for dates within the Unix epoch; good enough for a timestamp.
    let s = secs % 60;
    let m = (secs / 60) % 60;
    let h = (secs / 3600) % 24;
    let days = secs / 86400;

    // Days → year/month/day (proleptic Gregorian, no leap-seconds)
    let (year, month, day) = days_to_ymd(days);

    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year, month, day, h, m, s
    )
}

/// Converts a count of days since the Unix epoch to (year, month, day).
fn days_to_ymd(mut days: u64) -> (u64, u64, u64) {
    // 400-year Gregorian cycle = 146 097 days
    let y400 = days / 146_097;
    days %= 146_097;

    let y100 = (days / 36_524).min(3);
    days -= y100 * 36_524;

    let y4 = days / 1_461;
    days %= 1_461;

    let y1 = (days / 365).min(3);
    days -= y1 * 365;

    let year = y400 * 400 + y100 * 100 + y4 * 4 + y1 + 1970;

    let leap = (y1 == 0 && (y4 != 0 || y100 == 0)) as u64;
    let month_lengths = [31, 28 + leap, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut month = 1u64;
    for &len in &month_lengths {
        if days < len {
            break;
        }
        days -= len;
        month += 1;
    }

    (year, month, days + 1)
}
