//! Punto de entrada GTK4 y hoja de estilos de la ventana.

mod config;
mod timer;
mod ui;

use gtk4::{gdk, prelude::*, Application, CssProvider};

const ID: &str = "io.github.minimal_pomodoro.MinimalPomodoro";

fn main() -> gtk4::glib::ExitCode {
    let app = Application::builder().application_id(ID).build();
    app.connect_startup(|_| {
        let css = CssProvider::new();
        css.load_from_data(include_str!("style.css"));
        if let Some(display) = gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(
                &display,
                &css,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
    });
    app.connect_activate(|app| {
        if let Some(window) = app.active_window() {
            window.present();
        } else {
            ui::build(app);
        }
    });
    app.run()
}
