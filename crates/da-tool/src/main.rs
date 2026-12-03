use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::{env, fs};

use da_formats::szdd;

const USAGE: &str = "usage: da-tool expand <output-dir> <file>...";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.split_first() {
        Some((command, rest)) if command == "expand" => expand(rest),
        _ => Err(USAGE.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("da-tool: {error}");
            ExitCode::FAILURE
        }
    }
}

fn expand(args: &[String]) -> Result<(), Box<dyn Error>> {
    let Some((output_dir, inputs)) = args.split_first() else {
        return Err(USAGE.into());
    };
    if inputs.is_empty() {
        return Err(USAGE.into());
    }
    let output_dir = PathBuf::from(output_dir);
    fs::create_dir_all(&output_dir)?;
    for input in inputs {
        let input = Path::new(input);
        let output = expand_file(input, &output_dir)
            .map_err(|error| format!("{}: {error}", input.display()))?;
        println!("{} -> {}", input.display(), output.display());
    }
    Ok(())
}

fn expand_file(input: &Path, output_dir: &Path) -> Result<PathBuf, Box<dyn Error>> {
    let data = fs::read(input)?;
    let name = input
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("file name is not valid UTF-8")?;
    let (output_name, contents) = if szdd::is_szdd(&data) {
        let (header, contents) = szdd::expand(&data)?;
        (szdd::restore_name(name, &header), contents)
    } else {
        (name.to_owned(), data)
    };
    let output = output_dir.join(output_name);
    fs::write(&output, contents)?;
    Ok(output)
}
