//! Release tooling of FratoCAD. Not part of the program.
//!
//! `cargo run -p xtask -- <command>`:
//! - `icons`: draws the PNG sizes, the ICO files and the window icon from the SVG masters
//! - `licenses`: fails if a crate in the program has a licence outside the allowed list
//! - `notices [file]`: writes the third-party notices
//! - `manual`: the manual in `docs/handbuch` as one HTML file per language, `Handbuch.html` and `Manual.html`
//! - `package`: licence check, release build, portable ZIP and the MSI files;
//!   with `--trial [--version 0.9.1]...` the same under other names, to try the installer

mod commands_page;
mod icons;
mod manual;
mod msi_package;
mod notices;
mod package;
mod util;

use std::process::ExitCode;

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1);
    let command = arguments.next().unwrap_or_default();
    let rest: Vec<String> = arguments.collect();
    let result = match command.as_str() {
        "icons" => icons::run(),
        "licenses" => notices::check_command(),
        "notices" => notices::write_command(rest.first().map(String::as_str)),
        "manual" => manual::run(),
        "package" => package::run(&rest),
        _ => {
            eprintln!(
                "usage: cargo run -p xtask -- icons | licenses | notices [file] | manual | package"
            );
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("xtask: {message}");
            ExitCode::FAILURE
        }
    }
}
