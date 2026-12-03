#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod activity;
mod analytics;
mod app;
mod calendar;
mod dashboard;
mod database;
mod editors;
mod experience;
#[cfg(test)]
mod experience_tests;
mod focus;
mod icons;
mod locale;
mod model;
mod onboarding;
mod settings;
mod storage;
mod study;
mod theme;
mod theme_settings;
mod timer;
mod widgets;
mod workspace;

use eframe::egui;

fn main() {
    let (store, data, migrated) = match storage::Store::open() {
        Ok(profile) => profile,
        Err(error) => {
            startup_error(&format!(
                "Study Companion could not open its data.\n\n{error}"
            ));
            return;
        }
    };
    locale::set(data.preferences.language);
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1200.0, 850.0])
        .with_min_inner_size([760.0, 550.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    if let Err(error) = eframe::run_native(
        locale::translate("Study Companion"),
        options,
        Box::new(move |cc| {
            Ok(Box::new(app::StudyApp::new(
                &cc.egui_ctx,
                store,
                data,
                migrated,
            )))
        }),
    ) {
        startup_error(&format!("Study Companion could not start.\n\n{error}"));
    }
}

fn startup_error(message: &str) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
        let wide = |text: &str| {
            text.encode_utf16()
                .chain(std::iter::once(0))
                .collect::<Vec<_>>()
        };
        let message = wide(message);
        let title = wide("Study Companion");
        // The two NUL-terminated strings live through the modal Windows call.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                message.as_ptr(),
                title.as_ptr(),
                MB_ICONERROR,
            );
        }
    }
    #[cfg(not(windows))]
    eprintln!("{message}");
}
