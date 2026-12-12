slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    let main_window = AppWindow::new()?;

    let window_handle = main_window.as_weak();
    main_window.on_request_increase_value(move || {
        if let Some(window) = window_handle.upgrade() {
            let counter = window.get_counter();
            window.set_counter(counter + 1);
        }
    });

    main_window.run()
}
