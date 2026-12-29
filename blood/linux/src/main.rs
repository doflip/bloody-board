mod assets;
mod board;
mod bridge;
mod closing;
mod draft;
mod history;
mod history_tab;
mod icons;
mod live;
mod notice;
mod panel;
mod sidebar;
mod state;
#[cfg(test)]
mod store_tests;
mod ui;
mod widgets;

use std::ffi::OsString;
use std::path::PathBuf;

use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;

use crate::bridge::{Bridge, BridgeError};

/// The data file: `$BLOODY_BOARD_STORE` if it is set, else our own file in the user's data folder.
/// Never empty, because the core takes an empty location to mean a store in memory.
fn store_location(chosen: Option<OsString>, data_dir: PathBuf) -> Result<String, BridgeError> {
    let path = match chosen {
        Some(path) if !path.is_empty() => PathBuf::from(path),
        _ => data_dir.join("bloody-board").join("store.db"),
    };
    path.into_os_string().into_string().map_err(|path| {
        let message = format!("The data file path is not UTF-8: {}", path.to_string_lossy());
        BridgeError::local("storage", message)
    })
}

fn main() -> glib::ExitCode {
    if std::env::var_os("GSK_RENDERER").is_none() {
        // Use software rendering by default when no GPU renderer is requested.
        unsafe { std::env::set_var("GSK_RENDERER", "cairo") };
    }

    assets::load_fonts();

    let application = gtk::Application::builder()
        .application_id("io.github.doflip.BloodyBoard.Skeleton")
        .build();

    application.connect_activate(|application| {
        if let Some(window) = application.active_window() {
            window.present();
            return;
        }
        let bridge = store_location(
            std::env::var_os("BLOODY_BOARD_STORE"),
            glib::user_data_dir(),
        )
        .and_then(|location| Bridge::open(&location));
        let window = ui::build_window(application, bridge);
        window.present();
    });

    application.run_with_args::<&str>(&[])
}
