use std::{fs, io, path::Path};

use serde::{Deserialize, Serialize};
use slint::Color;

use crate::{CodeFormat, SortMode, ThemeMode};

/// A card as the app keeps it, with what the list order needs.
#[derive(Clone, Debug, PartialEq)]
pub struct CardRecord {
    pub name: String,
    pub color: Color,
    pub code: String,
    pub format: CodeFormat,
    /// Pinned cards stay at the top of the list.
    pub pinned: bool,
    /// How often the card was opened.
    pub uses: u32,
    /// When the card was last opened or created, in seconds since the Unix epoch.
    pub last_used: u64,
}

#[derive(Debug, Deserialize, Serialize)]
struct StoredCard {
    name: String,
    color: String,
    code: String,
    /// Missing in files saved before formats existed; Code 128 encodes any text.
    #[serde(default = "default_format")]
    format: String,
    // Missing in files saved before the list could be sorted.
    #[serde(default)]
    pinned: bool,
    #[serde(default)]
    uses: u32,
    #[serde(default)]
    last_used: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub theme: ThemeMode,
    pub sort: SortMode,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            sort: SortMode::Name,
        }
    }
}

#[derive(Debug, Default, Deserialize, Serialize)]
struct StoredSettings {
    #[serde(default)]
    theme: String,
    #[serde(default)]
    sort: String,
}

fn default_format() -> String {
    format_name(CodeFormat::Code128).to_owned()
}

fn format_name(format: CodeFormat) -> &'static str {
    match format {
        CodeFormat::Qr => "qr",
        CodeFormat::Ean13 => "ean13",
        CodeFormat::Ean8 => "ean8",
        CodeFormat::Upca => "upca",
        CodeFormat::Code39 => "code39",
        CodeFormat::Itf => "itf",
        _ => "code128",
    }
}

fn parse_format(name: &str) -> CodeFormat {
    match name {
        "qr" => CodeFormat::Qr,
        "ean13" => CodeFormat::Ean13,
        "ean8" => CodeFormat::Ean8,
        "upca" => CodeFormat::Upca,
        "code39" => CodeFormat::Code39,
        "itf" => CodeFormat::Itf,
        _ => CodeFormat::Code128,
    }
}

/// Reads a file, or `None` when it doesn't exist yet.
fn read_optional(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(contents) => Ok(Some(contents)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Replaces the file in one step, so a crash never leaves half a file.
fn write_atomically(path: &Path, contents: &[u8]) -> io::Result<()> {
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "storage path has no parent directory",
        )
    })?;
    fs::create_dir_all(parent)?;

    let temporary_path = path.with_extension("json.tmp");
    fs::write(&temporary_path, contents)?;
    fs::rename(temporary_path, path)
}

pub fn load(path: &Path) -> io::Result<Vec<CardRecord>> {
    let Some(contents) = read_optional(path)? else {
        return Ok(Vec::new());
    };

    let stored_cards: Vec<StoredCard> = serde_json::from_str(&contents)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;

    stored_cards
        .into_iter()
        .map(|stored| {
            let color = parse_color(&stored.color).ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("invalid card color: {}", stored.color),
                )
            })?;

            Ok(CardRecord {
                name: stored.name,
                color,
                code: stored.code,
                format: parse_format(&stored.format),
                pinned: stored.pinned,
                uses: stored.uses,
                last_used: stored.last_used,
            })
        })
        .collect()
}

/// Saves the cards in their custom order.
pub fn save(path: &Path, cards: &[CardRecord]) -> io::Result<()> {
    let stored_cards: Vec<StoredCard> = cards
        .iter()
        .map(|card| StoredCard {
            name: card.name.clone(),
            color: format!(
                "#{:02X}{:02X}{:02X}",
                card.color.red(),
                card.color.green(),
                card.color.blue()
            ),
            code: card.code.clone(),
            format: format_name(card.format).to_owned(),
            pinned: card.pinned,
            uses: card.uses,
            last_used: card.last_used,
        })
        .collect();

    let contents = serde_json::to_vec_pretty(&stored_cards)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    write_atomically(path, &contents)
}

/// Unknown or missing values fall back to the defaults.
pub fn load_settings(path: &Path) -> io::Result<Settings> {
    let Some(contents) = read_optional(path)? else {
        return Ok(Settings::default());
    };
    let stored: StoredSettings = serde_json::from_str(&contents)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;

    let theme = match stored.theme.as_str() {
        "light" => ThemeMode::Light,
        "dark" => ThemeMode::Dark,
        _ => ThemeMode::System,
    };
    let sort = match stored.sort.as_str() {
        "recent" => SortMode::Recent,
        "usage" => SortMode::Usage,
        "custom" => SortMode::Custom,
        _ => SortMode::Name,
    };
    Ok(Settings { theme, sort })
}

pub fn save_settings(path: &Path, settings: Settings) -> io::Result<()> {
    let theme = match settings.theme {
        ThemeMode::Light => "light",
        ThemeMode::Dark => "dark",
        _ => "system",
    };
    let sort = match settings.sort {
        SortMode::Recent => "recent",
        SortMode::Usage => "usage",
        SortMode::Custom => "custom",
        _ => "name",
    };
    let stored = StoredSettings {
        theme: theme.to_owned(),
        sort: sort.to_owned(),
    };
    let contents = serde_json::to_vec_pretty(&stored)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    write_atomically(path, &contents)
}

fn parse_color(value: &str) -> Option<Color> {
    let hex = value.strip_prefix('#').unwrap_or(value);
    if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }

    let red = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let green = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let blue = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(Color::from_rgb_u8(red, green, blue))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_colors() {
        assert_eq!(
            parse_color("#3044D6"),
            Some(Color::from_rgb_u8(0x30, 0x44, 0xD6))
        );
        assert_eq!(parse_color("invalid"), None);
        assert_eq!(parse_color("💙💚"), None);
    }

    #[test]
    fn saves_and_loads_card_records() {
        let directory = std::env::temp_dir().join(format!("simple-card-{}", std::process::id()));
        let path = directory.join("cards.json");
        let expected = CardRecord {
            name: "Example Card".to_owned(),
            color: Color::from_rgb_u8(0x30, 0x44, 0xD6),
            code: "1234567890".to_owned(),
            format: CodeFormat::Ean13,
            pinned: true,
            uses: 3,
            last_used: 1_700_000_000,
        };

        save(&path, std::slice::from_ref(&expected)).unwrap();
        let stored_json = fs::read_to_string(&path).unwrap();
        assert!(stored_json.contains("\"name\": \"Example Card\""));
        assert!(stored_json.contains("\"color\": \"#3044D6\""));
        assert!(stored_json.contains("\"code\": \"1234567890\""));
        assert!(stored_json.contains("\"format\": \"ean13\""));
        assert!(stored_json.contains("\"pinned\": true"));

        let loaded = load(&path).unwrap();
        assert_eq!(loaded, vec![expected]);

        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn old_records_default_to_code128() {
        let stored: Vec<StoredCard> =
            serde_json::from_str(r##"[{"name":"A","color":"#000000","code":"1"}]"##).unwrap();
        assert_eq!(parse_format(&stored[0].format), CodeFormat::Code128);
        assert!(!stored[0].pinned);
        assert_eq!(stored[0].uses, 0);
    }

    #[test]
    fn saves_and_loads_settings() {
        let directory =
            std::env::temp_dir().join(format!("simple-card-settings-{}", std::process::id()));
        let path = directory.join("settings.json");
        assert_eq!(load_settings(&path).unwrap(), Settings::default());

        let settings = Settings {
            theme: ThemeMode::Dark,
            sort: SortMode::Custom,
        };
        save_settings(&path, settings).unwrap();
        assert_eq!(load_settings(&path).unwrap(), settings);

        fs::remove_dir_all(directory).unwrap();
    }
}
