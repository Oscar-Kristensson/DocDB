//! Content-addressed asset store for the database build target.
//!
//! Every local image referenced by a book is copied to
//! `<output>/assets/img-<sha256>.<ext>` and the `src` in the emitted chunk
//! JSON is rewritten to `assets/img-<sha256>.<ext>` (relative to the DB root).
//!
//! # Skipping disk work between builds
//!
//! `<output>/assets/.cache.json` maps each source file (path relative to the
//! project root) to the `(size, mtime)` it had when it was last hashed, and
//! the asset name that produced. On the next build:
//!
//! | situation                                   | reads source | hashes | writes |
//! |---------------------------------------------|:-----------:|:------:|:------:|
//! | size + mtime unchanged, asset still on disk | no          | no     | no     |
//! | source changed, new content                 | yes         | yes    | yes    |
//! | source changed, content already stored      | yes         | yes    | no     |
//!
//! The directory listing of `assets/` is read once at startup, so "is the
//! asset still on disk?" costs no per-file syscall. Assets not referenced by
//! any book in this run are deleted at the end (mark-and-sweep), so the
//! store can't grow forever.
//!
//! The mtime/size check is the same heuristic `make` and `cargo` use. If you
//! ever replace an image with different content of identical size *and*
//! mtime, pass `force = true` to ignore the cache.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use parser::ast::{Arg, Block, FuncCall, Inline, Value};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const CACHE_FILE: &str = ".cache.json";
const CACHE_VERSION: u32 = 1;
const NAME_PREFIX: &str = "img-";
const TMP_PREFIX: &str = ".tmp-";

/// Directory name under the DB root; also the prefix of rewritten `src`s.
pub const ASSETS_DIR_NAME: &str = "assets";

// ── Cache on disk ─────────────────────────────────────────────────────────────

#[derive(Serialize, Deserialize, Default)]
struct CacheFile {
    version: u32,
    /// source path relative to the project root (forward slashes) -> entry
    entries: HashMap<String, CacheEntry>,
}

#[derive(Serialize, Deserialize, Clone)]
struct CacheEntry {
    size: u64,
    mtime_ns: u64,
    /// asset file name, e.g. `img-<sha256>.png`
    name: String,
}

// ── Public stats ──────────────────────────────────────────────────────────────

#[derive(Debug, Default, Clone, Copy)]
pub struct AssetStats {
    /// New files written to `assets/`.
    pub copied: usize,
    /// Sources whose size+mtime matched the cache: no read, no hash, no write.
    pub unchanged: usize,
    /// Sources that were read and hashed but whose content was already stored.
    pub deduped: usize,
    /// Stale assets deleted by the sweep.
    pub removed: usize,
}

impl std::fmt::Display for AssetStats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "assets: {} copied, {} unchanged, {} deduplicated, {} removed",
            self.copied, self.unchanged, self.deduped, self.removed
        )
    }
}

// ── The store ─────────────────────────────────────────────────────────────────

pub struct AssetStore {
    dir: PathBuf,
    /// Canonical project root; images may not resolve outside it.
    boundary: PathBuf,
    force: bool,

    cache: CacheFile,
    cache_dirty: bool,

    /// `img-*` files present in `dir` (kept up to date as we write).
    on_disk: HashSet<String>,
    /// Asset names referenced during this run (for the sweep).
    used: HashSet<String>,
    /// Joined (non-canonical) source path -> asset name, so repeated uses of
    /// one image in a build cost nothing.
    memo: HashMap<PathBuf, String>,

    current_book: String,
    book_assets: BTreeSet<String>,

    errors: Vec<String>,
    stats: AssetStats,
}

impl AssetStore {
    /// Opens (creating if needed) the store at `dir`, e.g. `<out>/assets`.
    /// `project_root` is the boundary images must stay inside.
    pub fn open(dir: &Path, project_root: &Path, force: bool) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let boundary = project_root.canonicalize()?;

        let cache = if force {
            CacheFile::default()
        } else {
            fs::read_to_string(dir.join(CACHE_FILE))
                .ok()
                .and_then(|s| serde_json::from_str::<CacheFile>(&s).ok())
                .filter(|c| c.version == CACHE_VERSION)
                .unwrap_or_default()
        };

        // One directory listing instead of an `exists()` per image.
        let mut on_disk = HashSet::new();
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if name.starts_with(NAME_PREFIX) {
                on_disk.insert(name);
            } else if name.starts_with(TMP_PREFIX) {
                // Leftover from an interrupted build.
                let _ = fs::remove_file(entry.path());
            }
        }

        Ok(Self {
            dir: dir.to_path_buf(),
            boundary,
            force,
            cache,
            cache_dirty: false,
            on_disk,
            used: HashSet::new(),
            memo: HashMap::new(),
            current_book: String::new(),
            book_assets: BTreeSet::new(),
            errors: Vec::new(),
            stats: AssetStats::default(),
        })
    }

    /// Call before processing each book: sets the name used in error
    /// messages and resets the per-book asset list.
    pub fn begin_book(&mut self, name: &str) {
        self.current_book = name.to_string();
        self.book_assets.clear();
    }

    /// Asset file names (not paths) used by the current book, sorted.
    /// Handy for an `assets` list in the book's `index.json`.
    pub fn book_assets(&self) -> Vec<String> {
        self.book_assets.iter().cloned().collect()
    }

    /// Finishes the build: sweeps unreferenced assets, prunes and saves the
    /// cache. Returns `Err` listing *every* image that failed (all of them,
    /// not just the first) if any did; in that case nothing is swept.
    pub fn finish(mut self) -> io::Result<AssetStats> {
        if self.errors.is_empty() {
            let stale: Vec<String> = self
                .on_disk
                .iter()
                .filter(|n| !self.used.contains(*n))
                .cloned()
                .collect();
            for name in stale {
                fs::remove_file(self.dir.join(&name))?;
                self.stats.removed += 1;
            }

            let before = self.cache.entries.len();
            let used = &self.used;
            self.cache.entries.retain(|_, e| used.contains(&e.name));
            if self.cache.entries.len() != before {
                self.cache_dirty = true;
            }
        }

        if self.cache_dirty {
            self.cache.version = CACHE_VERSION;
            let json = serde_json::to_vec_pretty(&self.cache)
                .map_err(|e| io::Error::new(ErrorKind::InvalidData, e))?;
            self.write_atomic(CACHE_FILE, &json)?;
        }

        if !self.errors.is_empty() {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                format!(
                    "{} image(s) could not be processed:\n  {}",
                    self.errors.len(),
                    self.errors.join("\n  ")
                ),
            ));
        }
        Ok(self.stats)
    }

    // ── AST walk ──────────────────────────────────────────────────────────────

    /// Rewrites the `src` of every local image in `blocks` to its hashed
    /// `assets/...` path. `base` is the directory relative `src`s are
    /// resolved against (the book directory). Remote URLs are left alone;
    /// failures are recorded and reported by [`finish`](Self::finish).
    pub fn rewrite_blocks(&mut self, base: &Path, blocks: &mut [Block]) {
        for block in blocks {
            self.rewrite_block(base, block);
        }
    }

    fn rewrite_block(&mut self, base: &Path, block: &mut Block) {
        match block {
            Block::Image(img) => {
                if let Some(new_src) = self.rewrite_src(base, &img.src) {
                    img.src = new_src;
                }
            }
            Block::Heading(h) => self.rewrite_inlines(base, &mut h.body),
            Block::Paragraph(inlines) => self.rewrite_inlines(base, inlines),
            Block::List(list) => {
                for item in &mut list.items {
                    self.rewrite_blocks(base, item);
                }
            }
            Block::Table(table) => {
                for row in &mut table.rows {
                    for cell in row {
                        self.rewrite_blocks(base, cell);
                    }
                }
            }
            Block::FuncCall(fc) => self.rewrite_func_call(base, fc),
            Block::EnvCommon(env) => {
                self.rewrite_blocks(base, &mut env.body);
                if let Some(title) = &mut env.title {
                    self.rewrite_inlines(base, title);
                }
            }
            Block::Note(note) => self.rewrite_blocks(base, &mut note.body),
            Block::CodeBlock(_) | Block::BlockMath(_) | Block::Plot(_) => {}
        }
    }

    fn rewrite_inlines(&mut self, base: &Path, inlines: &mut [Inline]) {
        for inline in inlines {
            match inline {
                Inline::Bold(inner) | Inline::Italic(inner) => self.rewrite_inlines(base, inner),
                Inline::FuncCall(fc) => self.rewrite_func_call(base, fc),
                Inline::Text(_)
                | Inline::Code(_)
                | Inline::InlineMath(_)
                | Inline::Ref(_)
                | Inline::Concept(_) => {}
            }
        }
    }

    fn rewrite_func_call(&mut self, base: &Path, fc: &mut FuncCall) {
        if let Some(bodies) = &mut fc.bodies {
            for body in bodies {
                self.rewrite_blocks(base, body);
            }
        }
        for arg in &mut fc.args {
            let value = match arg {
                Arg::Positional(v) => v,
                Arg::Named { value, .. } => value,
            };
            if let Value::Content(blocks) = value {
                self.rewrite_blocks(base, blocks);
            }
        }
    }

    // ── Single image ──────────────────────────────────────────────────────────

    /// Returns the new `src`, or `None` to leave it untouched (remote URL, or
    /// an error that has been recorded).
    fn rewrite_src(&mut self, base: &Path, src: &str) -> Option<String> {
        if is_remote(src) {
            return None;
        }

        let joined = base.join(src);
        let name = match self.memo.get(&joined) {
            Some(name) => name.clone(),
            None => match self.process(&joined) {
                Ok(name) => {
                    self.memo.insert(joined, name.clone());
                    name
                }
                Err(msg) => {
                    let msg = format!("book '{}': image '{}': {}", self.current_book, src, msg);
                    if !self.errors.contains(&msg) {
                        self.errors.push(msg);
                    }
                    return None;
                }
            },
        };

        self.used.insert(name.clone());
        self.book_assets.insert(name.clone());
        Some(format!("{ASSETS_DIR_NAME}/{name}"))
    }

    /// Resolve, validate, then ingest (cache-aware) a single asset. Returns the asset name.
    fn process(&mut self, joined: &Path) -> Result<String, String> {
        let canon = joined
            .canonicalize()
            .map_err(|e| format!("cannot access {}: {}", joined.display(), e))?;
        if !canon.starts_with(&self.boundary) {
            return Err(format!(
                "resolves outside the project directory ({})",
                canon.display()
            ));
        }

        let meta = fs::metadata(&canon).map_err(|e| e.to_string())?;
        if !meta.is_file() {
            return Err(format!("{} is not a file", canon.display()));
        }
        let size = meta.len();
        let mtime_ns = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);

        let key = canon
            .strip_prefix(&self.boundary)
            .unwrap_or(&canon)
            .to_string_lossy()
            .replace('\\', "/");

        // Fast path: nothing changed since the last build. mtime == 0 means
        // the platform couldn't tell us, so never trust the cache then.
        if !self.force && mtime_ns != 0 {
            if let Some(e) = self.cache.entries.get(&key) {
                if e.size == size && e.mtime_ns == mtime_ns && self.on_disk.contains(&e.name) {
                    self.stats.unchanged += 1;
                    return Ok(e.name.clone());
                }
            }
        }

        // Slow path: read + hash.
        let bytes = fs::read(&canon).map_err(|e| format!("failed to read: {e}"))?;
        let hash = format!("{:x}", Sha256::digest(&bytes));
        let ext = canon
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .filter(|e| !e.is_empty() && e.chars().all(|c| c.is_ascii_alphanumeric()))
            .unwrap_or_else(|| "bin".to_string());
        let name = format!("{NAME_PREFIX}{hash}.{ext}");

        if self.on_disk.contains(&name) {
            self.stats.deduped += 1;
        } else {
            self.write_atomic(&name, &bytes)
                .map_err(|e| format!("failed to write asset: {e}"))?;
            self.on_disk.insert(name.clone());
            self.stats.copied += 1;
        }

        self.cache.entries.insert(
            key,
            CacheEntry {
                size,
                mtime_ns,
                name: name.clone(),
            },
        );
        self.cache_dirty = true;
        Ok(name)
    }

    /// Write via temp file + rename so an interrupted build never leaves a
    /// truncated asset under a content-hash name (which would then be trusted
    /// forever).
    fn write_atomic(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let tmp = self.dir.join(format!("{TMP_PREFIX}{name}"));
        fs::write(&tmp, bytes)?;
        fs::rename(&tmp, self.dir.join(name))
    }
}

/// `http://`, `https://`, `data:` and protocol-relative URLs aren't files.
fn is_remote(src: &str) -> bool {
    let s = src.trim_start().to_ascii_lowercase();
    s.contains("://") || s.starts_with("data:") || s.starts_with("//")
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use parser::ast::Image;

    fn img(src: &str) -> Block {
        Block::Image(Image {
            src: src.into(),
            caption: None,
            id: None,
            label: None,
            height: None,
        })
    }

    fn src_of(b: &Block) -> &str {
        match b {
            Block::Image(i) => &i.src,
            _ => panic!("not an image"),
        }
    }

    /// project/ { book/{a.png, b.png}, shared.png }, out/assets
    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("project");
        let book = project.join("book");
        fs::create_dir_all(&book).unwrap();
        fs::write(book.join("a.png"), b"AAAA").unwrap();
        fs::write(book.join("b.png"), b"AAAA").unwrap(); // same bytes as a.png
        fs::write(project.join("shared.png"), b"SHARED").unwrap();
        let assets = tmp.path().join("out").join("assets");
        (tmp, project, assets)
    }

    fn build(
        project: &Path,
        assets: &Path,
        force: bool,
        blocks: &mut Vec<Block>,
    ) -> io::Result<AssetStats> {
        let mut s = AssetStore::open(assets, project, force)?;
        s.begin_book("book");
        s.rewrite_blocks(&project.join("book"), blocks);
        s.finish()
    }

    #[test]
    fn copies_dedupes_and_rewrites() {
        let (_t, project, assets) = setup();
        let mut blocks = vec![img("a.png"), img("b.png"), img("../shared.png")];
        let stats = build(&project, &assets, false, &mut blocks).unwrap();

        assert_eq!(src_of(&blocks[0]), src_of(&blocks[1])); // identical bytes -> one asset
        assert!(src_of(&blocks[0]).starts_with("assets/img-"));
        assert!(src_of(&blocks[0]).ends_with(".png"));
        assert_eq!(stats.copied, 2);
        assert_eq!(stats.deduped, 1);
        assert_eq!(
            fs::read_dir(&assets)
                .unwrap()
                .filter(|e| e
                    .as_ref()
                    .unwrap()
                    .file_name()
                    .to_str()
                    .unwrap()
                    .starts_with("img-"))
                .count(),
            2
        );
    }

    #[test]
    fn second_build_touches_nothing() {
        let (_t, project, assets) = setup();
        build(
            &project,
            &assets,
            false,
            &mut vec![img("a.png"), img("../shared.png")],
        )
        .unwrap();

        let mut blocks = vec![img("a.png"), img("../shared.png")];
        let stats = build(&project, &assets, false, &mut blocks).unwrap();
        assert_eq!((stats.copied, stats.deduped, stats.unchanged), (0, 0, 2));
    }

    #[test]
    fn changed_file_is_rehashed_and_old_asset_swept() {
        let (_t, project, assets) = setup();
        let mut first = vec![img("a.png")];
        build(&project, &assets, false, &mut first).unwrap();
        let old = src_of(&first[0]).to_string();

        fs::write(project.join("book/a.png"), b"CHANGED!").unwrap();
        let mut second = vec![img("a.png")];
        let stats = build(&project, &assets, false, &mut second).unwrap();

        assert_ne!(src_of(&second[0]), old);
        assert_eq!((stats.copied, stats.removed), (1, 1));
        assert!(!assets.join(old.trim_start_matches("assets/")).exists());
    }

    #[test]
    fn deleted_asset_is_restored_even_if_cached() {
        let (_t, project, assets) = setup();
        let mut first = vec![img("a.png")];
        build(&project, &assets, false, &mut first).unwrap();
        fs::remove_file(assets.join(src_of(&first[0]).trim_start_matches("assets/"))).unwrap();

        let stats = build(&project, &assets, false, &mut vec![img("a.png")]).unwrap();
        assert_eq!(stats.copied, 1);
    }

    #[test]
    fn unreferenced_assets_are_swept() {
        let (_t, project, assets) = setup();
        build(
            &project,
            &assets,
            false,
            &mut vec![img("a.png"), img("../shared.png")],
        )
        .unwrap();
        let stats = build(&project, &assets, false, &mut vec![img("a.png")]).unwrap();
        assert_eq!(stats.removed, 1);
    }

    #[test]
    fn force_ignores_cache() {
        let (_t, project, assets) = setup();
        build(&project, &assets, false, &mut vec![img("a.png")]).unwrap();
        let stats = build(&project, &assets, true, &mut vec![img("a.png")]).unwrap();
        assert_eq!((stats.unchanged, stats.deduped), (0, 1));
    }

    #[test]
    fn remote_urls_untouched_and_nested_blocks_walked() {
        let (_t, project, assets) = setup();
        let nested = Block::List(parser::ast::List {
            ordered: false,
            items: vec![vec![img("a.png")]],
        });
        let mut blocks = vec![img("https://example.com/x.png"), nested];
        build(&project, &assets, false, &mut blocks).unwrap();

        assert_eq!(src_of(&blocks[0]), "https://example.com/x.png");
        let Block::List(l) = &blocks[1] else { panic!() };
        assert!(src_of(&l.items[0][0]).starts_with("assets/img-"));
    }

    #[test]
    fn all_failures_reported_together() {
        let (_t, project, assets) = setup();
        let mut blocks = vec![
            img("missing1.png"),
            img("a.png"),
            img("missing2.png"),
            img("../../../etc/hosts"),
        ];
        let err = build(&project, &assets, false, &mut blocks)
            .unwrap_err()
            .to_string();
        assert!(err.contains("missing1.png") && err.contains("missing2.png"));
        assert!(
            err.contains("4 image(s)") || err.contains("3 image(s)"),
            "{err}"
        );
        assert_eq!(src_of(&blocks[0]), "missing1.png"); // left untouched
    }
}
