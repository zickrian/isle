// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

mod service;
mod shelf;
mod tile;
mod x11;

use std::env;

use gtk::{gdk, gio, glib, prelude::*};
use gtk4 as gtk;

use crate::shelf::ShelfWindow;

const APP_ID: &str = "io.github.zickrian.isle.ShelfWindow";

/// Starts the GTK app on X11 and the CPU renderer, then waits for D-Bus calls.
fn main() -> glib::ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    // SAFETY: called before GTK starts and before any other thread exists.
    unsafe { env::set_var("GDK_BACKEND", "x11") };
    // This small window uses about a third less memory rendered on the CPU than
    // the GPU. A renderer set by the user is kept.
    if env::var_os("GSK_RENDERER").is_none() {
        // SAFETY: as above.
        unsafe { env::set_var("GSK_RENDERER", "cairo") };
        // Nor are OpenGL and Vulkan loaded, which the CPU renderer never uses (GDK_DEBUG before
        // GTK 4.16, GDK_DISABLE since), unless the user set them.
        let (variable, value) = if gtk::minor_version() < 16 {
            ("GDK_DEBUG", "gl-disable,vulkan-disable")
        } else {
            ("GDK_DISABLE", "gl,vulkan")
        };
        if env::var_os(variable).is_none() {
            // SAFETY: as above.
            unsafe { env::set_var(variable, value) };
        }
    }

    // The bus name is owned by hand (not through GApplication) so the
    // interface is exported before anyone can call it.
    let app = gtk::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();

    app.connect_startup(|app| {
        // Type takes its size from the stylesheet alone, as the island's does: GNOME's Text Size reaches the
        // window only as the island's zoom (`SetZoom`), which may be less.
        if let Some(settings) = gtk::Settings::default() {
            settings.set_gtk_xft_dpi(96 * 1024);
        }
        load_css(1.0);
        if let Err(err) = start_service(app) {
            log::error!("could not offer the shelf window on D-Bus: {err}");
            app.quit();
        }
        // Stay running while hidden, waiting for the extension to call Show.
        std::mem::forget(app.hold());
    });
    app.connect_activate(|_| {});
    app.run()
}

/// Exports the shelf window's D-Bus interface, then takes the bus name; quits if it is taken.
fn start_service(app: &gtk::Application) -> Result<(), glib::Error> {
    let connection = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>)?;
    service::register(&connection, ShelfWindow::new(app))?;
    let app = app.clone();
    // The name stays owned for as long as the process runs.
    gio::bus_own_name_on_connection(
        &connection,
        APP_ID,
        gio::BusNameOwnerFlags::DO_NOT_QUEUE,
        |_, _| {},
        move |_, name| {
            log::info!("{name} is taken; another isle-shelf is running");
            app.quit();
        },
    );
    Ok(())
}

thread_local! {
    /// The shelf's stylesheet, loaded again when the island's zoom changes.
    static CSS: gtk::CssProvider = gtk::CssProvider::new();
}

/// Applies the shelf's stylesheet at `zoom` to the whole display, above the user's own `gtk.css`.
pub fn load_css(zoom: f64) {
    CSS.with(|provider| {
        provider.load_from_string(&zoomed(include_str!("style.css"), zoom));
        // Added once only: GTK keeps one entry for a provider however often it is added.
        gtk::style_context_add_provider_for_display(
            &gdk::Display::default().expect("GTK has no default display"),
            provider,
            gtk::STYLE_PROVIDER_PRIORITY_USER + 1,
        );
    });
}

/// `css` with every px length outside its comments `zoom` times as large, to the hundredth of a pixel
/// (textSizeRules.js's `zoomedStylesheet`, for the island's own stylesheet).
fn zoomed(css: &str, zoom: f64) -> String {
    if zoom == 1.0 {
        return css.to_owned();
    }
    let mut out = String::with_capacity(css.len() + 64);
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        let end = rest[start..]
            .find("*/")
            .map_or(rest.len(), |end| start + end + 2);
        zoom_lengths(&rest[..start], zoom, &mut out);
        out.push_str(&rest[start..end]);
        rest = &rest[end..];
    }
    zoom_lengths(rest, zoom, &mut out);
    out
}

/// Appends `css` (no comments in it) to `out`, each `<number>px` in it `zoom` times as large.
fn zoom_lengths(css: &str, zoom: f64, out: &mut String) {
    let bytes = css.as_bytes();
    let mut copied = 0;
    let mut at = 0;
    while let Some(found) = css[at..].find("px") {
        let end = at + found;
        at = end + 2;
        // Not the start of a longer word.
        if bytes
            .get(at)
            .is_some_and(|next| next.is_ascii_alphanumeric() || *next == b'_' || *next == b'-')
        {
            continue;
        }
        let mut start = end;
        while start > copied && (bytes[start - 1].is_ascii_digit() || bytes[start - 1] == b'.') {
            start -= 1;
        }
        if start > copied && bytes[start - 1] == b'-' {
            start -= 1;
        }
        // A number that stands alone, not the end of a name or a colour (`#4px`).
        let alone = start == 0
            || !(bytes[start - 1].is_ascii_alphanumeric()
                || matches!(bytes[start - 1], b'_' | b'#' | b'.' | b'-'));
        let Some(length) = css[start..end].parse::<f64>().ok().filter(|_| alone) else {
            continue;
        };
        out.push_str(&css[copied..start]);
        out.push_str(&((length * zoom * 100.0).round() / 100.0).to_string());
        copied = end;
    }
    out.push_str(&css[copied..]);
}

#[cfg(test)]
mod tests {
    use super::zoomed;

    #[test]
    fn px_lengths_grow_with_the_zoom() {
        let css = "/* 16px stays */ .a { padding: 6px 0; margin: -10px; min-height: 2.5em; }\n.b { border: 1px solid #4a4; top: .5px }";
        assert_eq!(
            zoomed(css, 1.25),
            "/* 16px stays */ .a { padding: 7.5px 0; margin: -12.5px; min-height: 2.5em; }\n.b { border: 1.25px solid #4a4; top: 0.63px }"
        );
        assert_eq!(zoomed(css, 1.0), css);
    }
}
