use clap::{Parser, Subcommand, ValueEnum, ValueHint};
use std::fs;
use std::io;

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
    /// Strict, throws an error if a tag is not defined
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
    path: String,

    /// PLC type to format to (defaults to ab for allen bradley)
    #[arg(long, value_enum, default_value_t = PlcType::AllenBradley)]
    plc: PlcType,

    /// Output path for the parsed program. Later may become a directory where the parsed files will all gos
    #[arg(short, long, value_hint = ValueHint::FilePath)]
    out: String,

    /// Path to tags if you have defined tags in a different file
    #[arg(short, long, value_hint = ValueHint::FilePath)]
    tags: String,

    /// Configuration for how the tags will be resolved when parsing
    #[arg(long, value_enum, default_value_t = TagOptions::None)]
    tag_resolver: TagOptions,

    #[command(subcommand)]
    command: Option<Commands>,
}

fn main() -> io::Result<()> {
    let args = Args::parse();

    let contents = fs::read_to_string(args.path)?;
    println!("{}", contents);
    return Ok(());
}
