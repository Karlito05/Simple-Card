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

    main_window.on_cards_changed(move |cards: ModelRc<crate::Card>| {
        if let Err(error) = persistence::save(&storage_path, &cards) {
            eprintln!("Could not save cards: {error}");
        }
    });

    main_window.run()
}

#[cfg(not(target_os = "android"))]
pub fn desktop_storage_path() -> PathBuf {
    let data_directory = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    data_directory.join("simple_card").join("cards.json")
}
