mod agent;
mod assets;
mod board;
mod bridge;
mod closing;
mod commits;
mod draft;
mod history;
mod history_tab;
mod icons;
mod links;
mod links_tab;
mod live;
mod lock;
mod notice;
mod panel;
mod repository;
mod search;
mod sidebar;
mod state;
#[cfg(test)]
mod store_tests;
mod ui;
mod waiting;
mod widgets;
mod worker;

use std::cell::OnceCell;
use std::ffi::OsString;
use std::path::PathBuf;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;

use crate::bridge::BridgeError;
use crate::worker::Core;

/// The data file: `$BLOODY_BOARD_STORE` if it is set, else our own file in the user's data folder.
/// Never empty, because the core takes an empty location to mean a store in memory.
fn store_location(chosen: Option<OsString>, data_dir: PathBuf) -> Result<String, BridgeError> {
    let path = match chosen {
        Some(path) if !path.is_empty() => PathBuf::from(path),
        _ => data_dir.join("bloody-board").join("store.db"),
    };
    path.into_os_string().into_string().map_err(|path| {
        let message = format!(
            "The data file path is not UTF-8: {}",
            path.to_string_lossy()
        );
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

    // Only the process that shows the window opens the data file.
    let core: Rc<OnceCell<Rc<Core>>> = Rc::default();
    let opened = Rc::clone(&core);
    application.connect_activate(move |application| {
        if let Some(window) = application.active_window() {
            window.present();
            return;
        }
        let core = opened.get_or_init(|| {
            let chosen = std::env::var_os("BLOODY_BOARD_STORE");
            Rc::new(Core::start(store_location(chosen, glib::user_data_dir())))
        });
        ui::open_window(application, Rc::clone(core));
    });

    let code = application.run_with_args::<&str>(&[]);
    if let Some(core) = core.get() {
        core.finish();
    }
    code
}
