use anyhow::{Context, Result, anyhow};
use clap::{Parser, Subcommand, ValueEnum, ValueHint};
use ladrs::program::Program;
use ladrs::{lexer, parser, semantic};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Subcommand, Clone, Debug)]
enum Commands {
    #[command(disable_version_flag = true)]
    TemplateNew {
        /// Name of the program
        #[arg(long, short)]
        name: String,

        /// Version to generate the template for
        #[arg(long, short, default_value_t = String::from("36.00"))]
        version: String,
    },
}

#[derive(ValueEnum, Clone, Debug)]
enum TagOptions {
    /// Resolve every tag and check array indices and integer bit numbers.
    #[value(name = "strict")]
    Strict,

    /// Smart, tries to define tags itself based on other tags
    /// and only throws an error if it can't determine type.
    #[value(name = "smart")]
    Smart,

    /// None, does not care if tags are defined or not, just generates
    /// the logic
    #[value(name = "none")]
    None,
}

#[derive(ValueEnum, Clone, Debug)]
enum PlcType {
    /// Allen Bradley
    #[value(name = "ab")]
    AllenBradley,

    /// Siemens
    #[value(name = "siemens")]
    Siemens,
}

#[derive(Parser, Debug)]
#[command(
    version = "0.0.1",
    about,
    long_about = "This is a rust cli app for generating PLC programs from basic logic"
)]
struct Args {
    /// Path to file containing your logic
    #[arg(short, long, value_hint = ValueHint::FilePath)]
    path: PathBuf,

    /// PLC type to format to (defaults to ab for allen bradley)
    #[arg(long, value_enum, default_value_t = PlcType::AllenBradley)]
    plc: PlcType,

    /// Output path for the parsed program. Later may become a directory where the parsed files will all gos
    #[arg(short, long, value_hint = ValueHint::FilePath)]
    out: PathBuf,

    /// Path to tags if you have defined tags in a different file
    #[arg(short, long, value_hint = ValueHint::FilePath, default_value_t=String::from(""))]
    tags: String,

    /// Configuration for how the tags will be resolved when parsing
    #[arg(long, value_enum, default_value_t = TagOptions::None)]
    tag_resolver: TagOptions,

    #[command(subcommand)]
    command: Option<Commands>,
}

/// Resolves `path` against `base` (or the current working directory if `None`).
/// Returns `path` unchanged if it is already absolute.
fn resolve_against_cwd(path: &Path, base: Option<&Path>) -> Result<PathBuf> {
    if path.is_absolute() {
        return Ok(path.to_path_buf());
    }

    let cwd = match base {
        Some(dir) => dir.to_path_buf(),
        None => env::current_dir().context("failed to read current working directory")?,
    };

    Ok(cwd.join(path))
}

fn main() -> Result<()> {
    let args = Args::parse();

    let resolved_path = resolve_against_cwd(&args.path, None)?;
    let contents = fs::read_to_string(&resolved_path)
        .with_context(|| format!("failed to read file at {}", resolved_path.display()))?;

    let program: Program = toml::from_str(&contents)
        .with_context(|| format!("failed to parse TOML at {}", resolved_path.display()))?;

    for (index, rung) in program.rungs.iter().enumerate() {
        let number = index + 1;
        let tokens = lexer::lex(&rung.logic)
            .map_err(|error| anyhow!("Failed to lex rung {number}. {error}"))?;
        let parsed = parser::parse(tokens)
            .map_err(|error| anyhow!("Failed to parse rung {number}. {error}"))?;

        if matches!(args.tag_resolver, TagOptions::Strict) {
            semantic::validate_paths(&parsed, &program.tags)
                .map_err(|error| anyhow!("Failed to resolve rung {number}. {error}"))?;
        }

        println!("Rung {number}\n{parsed:#?}");
    }

    Ok(())
}
