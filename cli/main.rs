use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum, ValueHint};
use ladrs::generators::allen_bradley;
use ladrs::program::Program;
use ladrs::tag::ProjectTags;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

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
    /// Resolve tag paths and check contact, output and comparison types.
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

    /// Output .L5X file or directory. Omit to print the parsed rungs.
    #[arg(short, long, value_hint = ValueHint::AnyPath)]
    out: Option<PathBuf>,

    /// Additional TOML file with a [tags] section
    #[arg(short, long, value_hint = ValueHint::FilePath)]
    tags: Option<PathBuf>,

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
    let start = Instant::now();
    let args = Args::parse();

    let resolved_path = resolve_against_cwd(&args.path, None)?;
    let contents = fs::read_to_string(&resolved_path)
        .with_context(|| format!("failed to read file at {}", resolved_path.display()))?;

    let mut program: Program = toml::from_str(&contents)
        .with_context(|| format!("failed to parse TOML at {}", resolved_path.display()))?;

    if let Some(path) = args.tags {
        #[derive(serde::Deserialize)]
        struct TagFile {
            tags: ProjectTags,
        }
        let contents = fs::read_to_string(&path)
            .with_context(|| format!("failed to read tags at {}", path.display()))?;
        let additional: TagFile = toml::from_str(&contents)
            .with_context(|| format!("failed to parse tags at {}", path.display()))?;
        program.tags.global.extend(additional.tags.global);
        program.tags.local.extend(additional.tags.local);
    }

    let strict = matches!(args.tag_resolver, TagOptions::Strict);
    let Some(out) = args.out else {
        let rungs = program.parse_rungs(strict).map_err(anyhow::Error::msg)?;
        for (index, (_, parsed)) in rungs.iter().enumerate() {
            println!("Rung {}\n{parsed:#?}", index + 1);
        }
        return Ok(());
    };

    let xml = match args.plc {
        PlcType::AllenBradley => {
            allen_bradley::generate_routine(&program, strict).map_err(anyhow::Error::msg)?
        }
        PlcType::Siemens => bail!("Siemens export is not implemented yet"),
    };
    let path = if out.is_dir() || out.extension().is_none() {
        out.join(format!("{}.L5X", program.name))
    } else if out
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("l5x"))
    {
        out
    } else {
        bail!("Expected an output directory or .L5X file");
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    fs::write(&path, xml).with_context(|| format!("failed to write {}", path.display()))?;
    println!(
        "Exported {} rungs to {} in {:?}",
        program.rungs.len(),
        path.display(),
        start.elapsed()
    );

    Ok(())
}
