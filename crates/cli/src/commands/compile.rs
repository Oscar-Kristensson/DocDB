use parser::ast::DocDBError;

use crate::commands::args::{CliError, Command, OptSpec, ParsedCommand};
use std::fs;
use std::path::Path;

use super::super::pretty_print;

// ─────────────────────────────────────────────────────────────────────────────
// Presets
// ─────────────────────────────────────────────────────────────────────────────

/// A named bundle of defaults for `compile`. A preset only supplies *defaults*:
/// anything given explicitly on the command line wins (see `Settings::resolve`).
struct Preset {
    name: &'static str,
    about: &'static str,
    format: &'static str,
    katex: bool,
    css: bool,
    inline_images: bool,
}

const PRESETS: &[Preset] = &[
    Preset {
        name: "web",
        about: "html with KaTeX and default CSS; images stay as links",
        format: "html",
        katex: true,
        css: true,
        inline_images: false,
    },
    Preset {
        name: "standalone",
        about: "single self-contained html file (KaTeX, CSS, images inlined as base64)",
        format: "html",
        katex: true,
        css: true,
        inline_images: true,
    },
];

fn find_preset(name: &str) -> Result<&'static Preset, CliError> {
    PRESETS
        .iter()
        .find(|p| p.name == name)
        .ok_or_else(|| CliError {
            message: format!(
                "Unknown preset '{}'. Available presets: {}",
                name,
                PRESETS
                    .iter()
                    .map(|p| p.name)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        })
}

fn print_presets() {
    println!("Available presets:");
    for p in PRESETS {
        println!("  {:<12} {}", p.name, p.about);
    }
}

/// The final, merged configuration used by `run`.
struct Settings {
    format: String,
    katex: bool,
    css: bool,
    inline_images: bool,
}

impl Settings {
    /// Precedence (highest first):
    ///   1. explicit `--format`
    ///   2. the preset's values
    ///   3. built-in defaults (json, no flags)
    ///
    /// Boolean flags can only be turned *on* from the command line (they have
    /// no `--no-...` form), so they are OR-ed with the preset: a preset can
    /// enable a flag, and the user can add more flags on top of it.
    fn resolve(cmd: &ParsedCommand) -> Result<Settings, CliError> {
        let preset = match cmd.get_option("preset") {
            Some(name) => Some(find_preset(name)?),
            None => None,
        };

        let format = cmd
            .get_option("format")
            .map(str::to_string)
            .or_else(|| preset.map(|p| p.format.to_string()))
            .unwrap_or_else(|| "json".to_string());

        Ok(Settings {
            format,
            katex: cmd.has_flag("h_katex") || preset.map_or(false, |p| p.katex),
            css: cmd.has_flag("h_css") || preset.map_or(false, |p| p.css),
            inline_images: cmd.has_flag("h_inline_images")
                || preset.map_or(false, |p| p.inline_images),
        })
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Command definition
// ─────────────────────────────────────────────────────────────────────────────

pub fn command() -> Command {
    let preset_help = format!(
        "apply a bundle of defaults ({}); explicit options override it",
        PRESETS
            .iter()
            .map(|p| p.name)
            .collect::<Vec<_>>()
            .join(", ")
    );

    Command::new("compile")
        .about("compile a document database file into a target format")
        .arg(OptSpec::option(
            "format",
            Some('f'),
            "output format (json, html, md, typ) [default: json, or the preset's format]",
        ))
        .arg(OptSpec::option("preset", Some('p'), &preset_help))
        .arg(OptSpec::flag("list_presets", None, "list available presets and exit"))
        .arg(OptSpec::option("out", Some('o'), "output file path [default: stdout]"))
        .arg(OptSpec::flag("h_katex", Some('k'), "add a script and link to the katex module (html only)"))
        .arg(OptSpec::flag("h_css", None, "add default css (html only)"))
        .arg(OptSpec::flag("h_inline_images", None, "inline images by converting loading from CWD using path and converting to base64 (html only)"))
        .handler(run)
}

// ─────────────────────────────────────────────────────────────────────────────
// Loading
// ─────────────────────────────────────────────────────────────────────────────

enum Source {
    File(parser::registry::ResolvedDocument),
    Book(project::Book),
}

impl Source {
    fn document(&self) -> &parser::registry::ResolvedDocument {
        match self {
            Source::File(doc) => doc,
            Source::Book(book) => book.document(),
        }
    }
}

fn parse_book(path: &Path) -> Result<project::Book, CliError> {
    match project::loader::load_book(path) {
        Ok(b) => Ok(b),
        Err(e) => Err(CliError::new(format!(
            "Error occured during parsing: \n{}",
            e
        ))),
    }
}

fn parse_file(path: &Path) -> Result<parser::registry::ResolvedDocument, CliError> {
    let source = fs::read_to_string(path).map_err(|e| CliError {
        message: format!("File loading failed: {}", e),
    })?;

    pretty_print::heading2("Parsing file");

    let document = match parser::parser::parse(&source) {
        Ok(doc) => doc,
        Err(e) => {
            return Err(CliError {
                message: format!("An error occured during parsing: {}", e.message),
            });
        }
    };

    let document = match parser::lower::lower_document(document) {
        Ok(doc) => doc,
        Err(e) => {
            return Err(CliError {
                message: format!("An error occured during function lowering: {}", e.message),
            });
        }
    };

    Ok(parser::semantic::resolve(document))
}

// ─────────────────────────────────────────────────────────────────────────────
// Run
// ─────────────────────────────────────────────────────────────────────────────

fn run(cmd: &ParsedCommand) -> Result<(), CliError> {
    if cmd.has_flag("list_presets") {
        print_presets();
        return Ok(());
    }

    let path_str = cmd.positional(0).ok_or_else(|| CliError {
        message: "compile requires a file path, e.g. `docdb compile documents/file.db`".into(),
    })?;

    let path = Path::new(path_str);

    if !path.exists() {
        return Err(CliError {
            message: format!("The provided file path {} does not exist", path_str),
        });
    }

    // Merge preset + explicit options before doing any work, so a bad preset
    // name fails fast.
    let settings = Settings::resolve(cmd)?;
    let format = settings.format.as_str();

    if cmd.has_flag("verbose") {
        println!("compiling '{}' -> format '{}'", path_str, format);
        if let Some(name) = cmd.get_option("preset") {
            println!(
                "preset '{}': katex={}, css={}, inline_images={}",
                name, settings.katex, settings.css, settings.inline_images
            );
        }
    }

    // html-only settings on a non-html format are silently meaningless; say so.
    if format != "html"
        && (settings.katex || settings.css || settings.inline_images)
        && cmd.get_option("format").is_some()
        && cmd.get_option("preset").is_some()
    {
        eprintln!(
            "note: html-only settings from preset '{}' are ignored for format '{}'",
            cmd.get_option("preset").unwrap_or_default(),
            format
        );
    }

    let output_path = cmd.get_option("out");

    pretty_print::heading2("Loading file");

    let source = if path.is_file() {
        Source::File(parse_file(path)?)
    } else {
        println!("Parsing book {}", path.to_str().unwrap());
        Source::Book(parse_book(path)?)
    };

    pretty_print::heading2("Generating output");

    let resolved_document: &parser::registry::ResolvedDocument = source.document();

    // NOTE: This seems like a weird solution
    let mut html_generator: Option<generators::html::HtmlGen> = None;

    let output = match format {
        "json" => {
            let mut generator = generators::json::JsonGen::new();
            generator.generate_pretty(resolved_document)
        }
        "html" => {
            let mut generator =
                generators::html::HtmlGen::new(settings.inline_images).with_merged_proofs(true);
            let res = generator.generate(resolved_document, settings.katex, settings.css);
            html_generator = Some(generator);
            res
        }
        "typ" | "typst" => {
            let mut generator = generators::typst::TypstGen::new();
            generator.generate(resolved_document)
        }
        "md" | "markdown" => generators::md::MarkdownGen.generate(resolved_document),
        _ => {
            return Err(CliError {
                message: format!("Invalid format: {}", format),
            });
        }
    };

    match output_path {
        Some(path) => match fs::write(format!("{}.{}", path, format), output) {
            Ok(_) => println!("Wrote output to {}.{}", path, format),
            Err(e) => {
                return Err(CliError {
                    message: e.to_string(),
                });
            }
        },
        // If no path is specified, print to stdout
        None => println!("Output: \n{}", output),
    };

    if !resolved_document.errors.is_empty() {
        println!("Some errors occured during compilation:");
        resolved_document.print_errors();
    }

    if let Some(ref html_generator) = html_generator {
        html_generator.maybe_print_messages();
    }

    println!("compiled '{}' as {}", path_str, format);
    Ok(())
}
