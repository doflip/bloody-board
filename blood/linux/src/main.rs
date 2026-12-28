mod bridge;
mod state;
mod ui;

use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;

use crate::bridge::Bridge;

fn main() -> glib::ExitCode {
    if std::env::var_os("GSK_RENDERER").is_none() {
        // Use software rendering by default when no GPU renderer is requested.
        unsafe { std::env::set_var("GSK_RENDERER", "cairo") };
    }

    let application = gtk::Application::builder()
        .application_id("io.github.doflip.BloodyBoard.Skeleton")
        .build();

    application.connect_activate(|application| {
        if let Some(window) = application.active_window() {
            window.present();
            return;
        }
        let bridge = Bridge::open("");
        let window = ui::build_window(application, bridge);
        window.present();
    });

    application.run_with_args::<&str>(&[])
}
