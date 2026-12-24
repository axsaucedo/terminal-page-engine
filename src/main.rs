mod json;
mod load;
mod mac;
mod parse;
mod serve;

use std::process::exit;

const USAGE: &str = "usage: page-engine serve ROOT";

fn main() {
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["serve", root] if !std::path::Path::new(root).is_dir() => fail(&format!("not a folder: {root}")),
        ["serve", _] => {
            if let Err(error) = serve::serve() {
                fail(&format!("serve stopped: {error}"));
            }
        }
        _ => fail(USAGE),
    }
}

fn fail(message: &str) -> ! {
    eprintln!("{message}");
    exit(2);
}