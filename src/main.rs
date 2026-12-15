mod app;
mod codes;
mod library;
mod persistence;
#[cfg(test)]
mod scan;

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    app::run(app::desktop_storage_path())
}
