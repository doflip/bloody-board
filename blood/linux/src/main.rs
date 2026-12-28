use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;

#[link(name = "bloody_board_core")]
unsafe extern "C" {
    fn bloody_board_core_abi_version() -> u32;
}

fn main() -> glib::ExitCode {
    if std::env::var_os("GSK_RENDERER").is_none() {
        // The skeleton uses flat text and needs no GPU renderer.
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

        let window = gtk::ApplicationWindow::builder()
            .application(application)
            .title("Bloody Board — Blood core skeleton")
            .default_width(480)
            .default_height(240)
            .build();
        let version = unsafe { bloody_board_core_abi_version() };
        let label = gtk::Label::builder()
            .label(format!("Blood core connected (ABI {})", version))
            .build();
        window.set_child(Some(&label));
        window.present();
    });
    application.run_with_args::<&str>(&[])
}
