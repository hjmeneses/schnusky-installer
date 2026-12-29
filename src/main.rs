// En la versión final no se abre una consola junto con la ventana
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cli;
mod gui;
mod i18n;
mod index;
mod job;
mod net;
mod obs;
mod ops;
mod packs;
mod place;
mod settings;
mod win;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args = match cli::parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(e) => {
            win::attach_console();
            eprintln!("{e}\n\n{}", cli::HELP);
            return ExitCode::from(2);
        }
    };
    if !args.clear.is_empty() {
        win::only_system_dlls();
    }
    if args.is_console() {
        win::attach_console();
        return cli::run(&args);
    }
    match gui::run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            win::attach_console();
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
