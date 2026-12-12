slint::include_modules!();

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    slint::android::init(app).unwrap();

    let main_window = AppWindow::new().unwrap();
    let window_handle = main_window.as_weak();
    main_window.on_request_increase_value(move || {
        if let Some(window) = window_handle.upgrade() {
            let counter = window.get_counter();
            window.set_counter(counter + 1);
        }
    });

    main_window.run().unwrap();
}
