use std::{fs, io, path::Path};

use serde::{Deserialize, Serialize};
use slint::{Color, Model, ModelRc, SharedString, VecModel};

use crate::{Card, CodeFormat};

#[derive(Debug, Deserialize, Serialize)]
struct StoredCard {
    name: String,
    color: String,
    code: String,
    /// Missing in files saved before formats existed; Code 128 encodes any text.
    #[serde(default = "default_format")]
    format: String,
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

pub fn load(path: &Path) -> io::Result<Vec<Card>> {
    let contents = match fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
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

            Ok(Card {
                name: SharedString::from(stored.name),
                color,
                code: SharedString::from(stored.code),
                format: parse_format(&stored.format),
            })
        })
        .collect()
}

pub fn save(path: &Path, cards: &ModelRc<Card>) -> io::Result<()> {
    let stored_cards: Vec<StoredCard> = (0..cards.row_count())
        .filter_map(|index| cards.row_data(index))
        .map(|card| StoredCard {
            name: card.name.to_string(),
            color: format!(
                "#{:02X}{:02X}{:02X}",
                card.color.red(),
                card.color.green(),
                card.color.blue()
            ),
            code: card.code.to_string(),
            format: format_name(card.format).to_owned(),
        })
        .collect();

    let contents = serde_json::to_vec_pretty(&stored_cards)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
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

pub fn model(cards: Vec<Card>) -> ModelRc<Card> {
    ModelRc::new(VecModel::from(cards))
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
        let expected = Card {
            name: SharedString::from("Example Card"),
            color: Color::from_rgb_u8(0x30, 0x44, 0xD6),
            code: SharedString::from("1234567890"),
            format: CodeFormat::Ean13,
        };

        save(&path, &model(vec![expected.clone()])).unwrap();
        let stored_json = fs::read_to_string(&path).unwrap();
        assert!(stored_json.contains("\"name\": \"Example Card\""));
        assert!(stored_json.contains("\"color\": \"#3044D6\""));
        assert!(stored_json.contains("\"code\": \"1234567890\""));
        assert!(stored_json.contains("\"format\": \"ean13\""));

        let loaded = load(&path).unwrap();
        assert_eq!(loaded, vec![expected]);

        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn old_records_default_to_code128() {
        let stored: Vec<StoredCard> =
            serde_json::from_str(r##"[{"name":"A","color":"#000000","code":"1"}]"##).unwrap();
        assert_eq!(parse_format(&stored[0].format), CodeFormat::Code128);
    }
}
