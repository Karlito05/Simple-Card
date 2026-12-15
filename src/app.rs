use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[cfg(not(target_os = "android"))]
use std::env;

use slint::{ComponentHandle, ModelRc, PlatformError};

use crate::library::Library;
use crate::persistence::Settings;
use crate::{AppSettings, AppWindow, CodeRenderer, codes, persistence};

/// `storage_path` is the cards file; the settings are saved next to it.
pub fn run(storage_path: PathBuf) -> Result<(), PlatformError> {
    let main_window = AppWindow::new()?;
    let renderer = main_window.global::<CodeRenderer>();
    renderer.on_render(|format, value| codes::render(format, &value));
    renderer.on_validate(|format, value| codes::validate(format, &value).into());

    let settings_path = storage_path.with_file_name("settings.json");
    let settings = persistence::load_settings(&settings_path).unwrap_or_else(|error| {
        eprintln!("Could not load settings: {error}");
        Settings::default()
    });
    let records = persistence::load(&storage_path).unwrap_or_else(|error| {
        eprintln!("Could not load saved cards: {error}");
        Vec::new()
    });

    let library = Rc::new(RefCell::new(Library::new(records, settings.sort)));
    main_window.set_cards(ModelRc::from(library.borrow().model()));
    connect_settings(&main_window, settings, settings_path, library.clone());
    connect_cards(&main_window, storage_path, library);

    #[cfg(target_os = "android")]
    connect_camera(&main_window);

    main_window.run()
}

fn connect_settings(
    main_window: &AppWindow,
    settings: Settings,
    path: PathBuf,
    library: Rc<RefCell<Library>>,
) {
    let app_settings = main_window.global::<AppSettings>();
    app_settings.set_theme(settings.theme);
    app_settings.set_sort(settings.sort);

    let window = main_window.as_weak();
    app_settings.on_changed(move || {
        let Some(window) = window.upgrade() else { return };
        let app_settings = window.global::<AppSettings>();
        let settings = Settings {
            theme: app_settings.get_theme(),
            sort: app_settings.get_sort(),
        };
        library.borrow_mut().set_sort(settings.sort);
        if let Err(error) = persistence::save_settings(&path, settings) {
            eprintln!("Could not save settings: {error}");
        }
    });
}

/// Every change to the cards goes through the library, which keeps the list
/// sorted, and is saved right away. Callbacks that can move a card return its
/// new row, so the UI keeps showing the same card.
fn connect_cards(main_window: &AppWindow, path: PathBuf, library: Rc<RefCell<Library>>) {
    let path = Rc::new(path);
    // Runs a change, saves the cards and updates the pinned count.
    let change = {
        let window = main_window.as_weak();
        move |action: &dyn Fn(&mut Library) -> Option<usize>| -> i32 {
            let mut library = library.borrow_mut();
            let row = action(&mut library);
            save(&path, &library);
            if let Some(window) = window.upgrade() {
                window.set_pinned_count(library.pinned_count() as i32);
            }
            row.map_or(-1, |row| row as i32)
        }
    };
    change(&|_| None);

    let run = change.clone();
    main_window.on_card_opened(move |row| run(&|library| library.record_use(row as usize)));

    let run = change.clone();
    main_window.on_card_added(move |name, color, code, format| {
        run(&|library| Some(library.add(&name, color, &code, format)))
    });

    let run = change.clone();
    main_window.on_card_edited(move |row, name, color, code, format| {
        run(&|library| library.edit(row as usize, &name, color, &code, format))
    });

    let run = change.clone();
    main_window.on_card_deleted(move |row| {
        run(&|library| library.delete(row as usize).map(|()| 0));
    });

    let run = change.clone();
    main_window.on_card_pin_toggled(move |row| run(&|library| library.toggle_pin(row as usize)));

    main_window.on_card_moved(move |from, to| {
        change(&|library| {
            library
                .move_card(from as usize, to as usize)
                .then_some(to as usize)
        });
    });
}

fn save(path: &Path, library: &Library) {
    if let Err(error) = persistence::save(path, library.records()) {
        eprintln!("Could not save cards: {error}");
    }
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
