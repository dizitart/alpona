//! Alpona: see where disk space went, preview a cleanup, then do it.
#![cfg_attr(windows, windows_subsystem = "windows")]
mod cli;
mod map;
mod ui;

fn main() {
    alpona_core::list::forbid_cloud_downloads();
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(feature = "shots")]
    if std::env::var_os("ALPONA_SHOTS").is_some() {
        return ui::shots::shots();
    }
    #[cfg(windows)]
    if !args.is_empty() {
        alpona_core::win::use_console();
    }
    match cli::run(&args) {
        None => ui::open(),
        Some(Ok(())) => {}
        Some(Err(e)) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
