use clap::Parser;
use std::fs;
use std::io;

#[derive(Parser, Debug)]
#[command(
    version = "0.0.1",
    about,
    long_about = "This is a rust cli app for generating PLC programs from basic logic"
)]
struct Args {
    // Path to file containing your logic
    #[arg(short, long)]
    path: String,

    // PLC type to format to (defaults to ab for allen bradley)
    #[arg(long, default_value_t = String::from("ab"))]
    plc: String,

    // Output path for the parsed program. Later may become a directory where the parsed files will all gos
    #[arg(short, long)]
    out: String,
}

fn main() -> io::Result<()> {
    let args = Args::parse();

    let contents = fs::read_to_string(args.path)?;
    println!("{}", contents);
    return Ok(());
}
