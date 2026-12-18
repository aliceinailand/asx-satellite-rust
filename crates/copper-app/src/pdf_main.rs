use gtk4::prelude::*;
use libadwaita as adw;
use std::path::PathBuf;

fn main() {
    let Some(path) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("Usage: asx-pdf FILE.pdf");
        std::process::exit(2);
    };
    let app = adw::Application::new(Some("com.alison.ASX.Pdf"), gtk4::gio::ApplicationFlags::NON_UNIQUE);
    app.connect_activate(move |app| {
        match copper_app::features::asx_pdf_viewer::present_pdf_file(&path, None) {
            Ok(window) => {
                window.set_application(Some(app));
                window.present();
            }
            Err(error) => {
                eprintln!("{error}");
                app.quit();
            }
        }
    });
    app.run_with_args::<&str>(&[]);
}
