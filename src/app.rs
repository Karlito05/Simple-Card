use std::path::PathBuf;

#[cfg(not(target_os = "android"))]
use std::env;

use slint::{ComponentHandle, ModelRc, PlatformError};

use crate::{AppWindow, CodeRenderer, codes, persistence};

pub fn run(storage_path: PathBuf) -> Result<(), PlatformError> {
    let main_window = AppWindow::new()?;
    let renderer = main_window.global::<CodeRenderer>();
    renderer.on_render(|format, value| codes::render(format, &value));
    renderer.on_validate(|format, value| codes::validate(format, &value).into());

    match persistence::load(&storage_path) {
        Ok(cards) => main_window.set_cards(persistence::model(cards)),
        Err(error) => eprintln!("Could not load saved cards: {error}"),
    }

    #[cfg(target_os = "android")]
    connect_camera(&main_window);

    main_window.on_cards_changed(move |cards: ModelRc<crate::Card>| {
        if let Err(error) = persistence::save(&storage_path, &cards) {
            eprintln!("Could not save cards: {error}");
        }
    });

    main_window.run()
}

#[cfg(target_os = "android")]
fn connect_camera(main_window: &AppWindow) {
    use crate::camera;

    main_window.set_camera_available(true);
    let window = main_window.as_weak();
    main_window.on_camera_start(move || camera::start(window.clone()));
    let window = main_window.as_weak();
    main_window.on_camera_stop(move || {
        camera::stop();
        if let Some(window) = window.upgrade() {
            window.set_camera_frame(Default::default());
        }
    });
    let window = main_window.as_weak();
    main_window.on_camera_capture(move || {
        if let (Some(color), Some(window)) = (camera::capture_color(), window.upgrade()) {
            window.invoke_front_captured(color);
        }
    });
}

#[cfg(not(target_os = "android"))]
pub fn desktop_storage_path() -> PathBuf {
    let data_directory = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    data_directory.join("simple_card").join("cards.json")
}
