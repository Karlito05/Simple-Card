mod app;
mod codes;
mod persistence;

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    app::run(app::desktop_storage_path())
}
