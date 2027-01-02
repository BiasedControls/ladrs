use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum, ValueHint};
use ladrs::generators::{allen_bradley, siemens};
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
    version,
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

    /// Siemens block to export (defaults to fc).
    #[arg(long, value_name = "fc|fb|db")]
    block: Option<siemens::Block>,

    /// Output directory or file (.L5X for AB, .xml for Siemens). Omit to print parsed rungs.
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
    if args.block.is_some() && !matches!(args.plc, PlcType::Siemens) {
        bail!("--block requires --plc siemens");
    }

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
        program.tags.udts.extend(additional.tags.udts);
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

    let block = args.block.unwrap_or(siemens::Block::Fc);
    let extension = match args.plc {
        PlcType::AllenBradley => "L5X",
        PlcType::Siemens => "xml",
    };
    
    let path = if out.is_dir() || out.extension().is_none() {
        let name = match args.plc {
            PlcType::AllenBradley => program.name.clone(),
            PlcType::Siemens => format!("{}_{}", block.prefix(), program.name),
        };
        out.join(format!("{name}.{extension}"))
    } else if out
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
    {
        out
    } else {
        bail!("Expected an output directory or .{extension} file");
    };

    let xml = match args.plc {
        PlcType::AllenBradley => allen_bradley::generate_routine(&program, strict),
        PlcType::Siemens => siemens::generate_block(&program, block, strict),
    }
    .map_err(anyhow::Error::msg)?;

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }

    fs::write(&path, xml).with_context(|| format!("failed to write {}", path.display()))?;
    let exported = if matches!(args.plc, PlcType::Siemens) && block == siemens::Block::Db {
        format!("{} tags", program.tags.count())
    } else {
        format!("{} rungs", program.rungs.len())
    };

    println!(
        "Exported {exported} to {} in {:?}",
        path.display(),
        start.elapsed()
    );

    Ok(())
}
