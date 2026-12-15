#[cfg(target_os = "android")]
mod app;
#[cfg(target_os = "android")]
mod camera;
#[cfg(target_os = "android")]
mod codes;
#[cfg(target_os = "android")]
mod library;
#[cfg(target_os = "android")]
mod persistence;
#[cfg(target_os = "android")]
mod scan;

slint::include_modules!();

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    let storage_path = app
        .internal_data_path()
        .expect("Android internal data directory is unavailable")
        .join("cards.json");
    camera::init(app.clone());
    slint::android::init(app).unwrap();

    app::run(storage_path).unwrap();
}
