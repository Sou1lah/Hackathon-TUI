use ratatui::{style::Color, widgets::BorderType};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    pub name: String,
    pub bg: Color,
    pub bg2: Color,
    pub fg: Color,
    pub dim: Color,
    pub border: Color,
    pub accent: Color,
    pub accent2: Color,
    pub ok: Color,
    pub warn: Color,
    pub err: Color,
    pub sel: Color,
    pub border_type: BorderType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BorderStyle {
    Rounded,
    Plain,
    Double,
}

impl Default for BorderStyle {
    fn default() -> Self {
        Self::Rounded
    }
}

impl From<BorderStyle> for BorderType {
    fn from(style: BorderStyle) -> Self {
        match style {
            BorderStyle::Rounded => BorderType::Rounded,
            BorderStyle::Plain => BorderType::Plain,
            BorderStyle::Double => BorderType::Double,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct ThemeFile {
    #[serde(default)]
    pub theme: ThemeOptions,
    #[serde(default)]
    pub colors: ColorOverrides,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct ThemeOptions {
    pub name: String,
    pub border: BorderStyle,
    pub accent: Option<String>,
}

impl Default for ThemeOptions {
    fn default() -> Self {
        Self {
            name: "tokyo-night".into(),
            border: BorderStyle::Rounded,
            accent: None,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
#[serde(default)]
pub struct ColorOverrides {
    pub bg: Option<String>,
    pub bg2: Option<String>,
    pub fg: Option<String>,
    pub dim: Option<String>,
    pub border: Option<String>,
    pub accent: Option<String>,
    pub accent2: Option<String>,
    pub ok: Option<String>,
    pub warn: Option<String>,
    pub err: Option<String>,
    pub sel: Option<String>,
}

impl Theme {
    pub const ACCENTS: [&'static str; 7] = [
        "",
        "#7aa2f7",
        "#f7768e",
        "#9ece6a",
        "#e0af68",
        "#bb9af7",
        "#2ac3de",
    ];

    pub const BORDERS: [&'static str; 3] = ["rounded", "plain", "double"];

    pub const NAMES: [&'static str; 6] = [
        "tokyo-night",
        "catppuccin",
        "gruvbox",
        "nord",
        "dracula",
        "solarized-light",
    ];

    pub fn from_file(file: &ThemeFile) -> Result<Self, String> {
        let mut theme = Self::builtin(&file.theme.name)?;
        theme.border_type = file.theme.border.into();
        if let Some(value) = &file.theme.accent {
            theme.accent = parse_color(value)?;
        }
        apply_override(&mut theme.bg, file.colors.bg.as_deref())?;
        apply_override(&mut theme.bg2, file.colors.bg2.as_deref())?;
        apply_override(&mut theme.fg, file.colors.fg.as_deref())?;
        apply_override(&mut theme.dim, file.colors.dim.as_deref())?;
        apply_override(&mut theme.border, file.colors.border.as_deref())?;
        apply_override(&mut theme.accent, file.colors.accent.as_deref())?;
        apply_override(&mut theme.accent2, file.colors.accent2.as_deref())?;
        apply_override(&mut theme.ok, file.colors.ok.as_deref())?;
        apply_override(&mut theme.warn, file.colors.warn.as_deref())?;
        apply_override(&mut theme.err, file.colors.err.as_deref())?;
        apply_override(&mut theme.sel, file.colors.sel.as_deref())?;
        Ok(theme)
    }

    pub fn from_toml(input: &str) -> Result<(Self, ThemeFile), String> {
        let file: ThemeFile =
            toml::from_str(input).map_err(|error| format!("invalid theme.toml: {error}"))?;
        let theme = Self::from_file(&file)?;
        Ok((theme, file))
    }

    pub fn builtin(name: &str) -> Result<Self, String> {
        let colors = match name {
            "tokyo-night" => [
                "#1a1b26", "#16161e", "#c0caf5", "#565f89", "#3b4261", "#7aa2f7", "#bb9af7",
                "#9ece6a", "#e0af68", "#f7768e", "#292e42",
            ],
            "catppuccin" => [
                "#1e1e2e", "#181825", "#cdd6f4", "#6c7086", "#45475a", "#cba6f7", "#89b4fa",
                "#a6e3a1", "#f9e2af", "#f38ba8", "#313244",
            ],
            "gruvbox" => [
                "#282828", "#1d2021", "#ebdbb2", "#928374", "#504945", "#fabd2f", "#fe8019",
                "#b8bb26", "#d79921", "#fb4934", "#3c3836",
            ],
            "nord" => [
                "#2e3440", "#272c36", "#d8dee9", "#7b88a1", "#434c5e", "#88c0d0", "#81a1c1",
                "#a3be8c", "#ebcb8b", "#bf616a", "#3b4252",
            ],
            "dracula" => [
                "#282a36", "#21222c", "#f8f8f2", "#6272a4", "#44475a", "#bd93f9", "#ff79c6",
                "#50fa7b", "#f1fa8c", "#ff5555", "#44475a",
            ],
            "solarized-light" => [
                "#fdf6e3", "#eee8d5", "#586e75", "#93a1a1", "#d3cbb7", "#268bd2", "#6c71c4",
                "#859900", "#b58900", "#dc322f", "#e6dfc8",
            ],
            _ => return Err(format!("unknown theme {:?}", name)),
        };
        let parsed = colors
            .iter()
            .map(|value| parse_color(value))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            name: name.into(),
            bg: parsed[0],
            bg2: parsed[1],
            fg: parsed[2],
            dim: parsed[3],
            border: parsed[4],
            accent: parsed[5],
            accent2: parsed[6],
            ok: parsed[7],
            warn: parsed[8],
            err: parsed[9],
            sel: parsed[10],
            border_type: BorderType::Rounded,
        })
    }

    pub fn monochrome() -> Self {
        Self {
            name: "monochrome".into(),
            bg: Color::Rgb(0, 0, 0),
            bg2: Color::Rgb(0, 0, 0),
            fg: Color::Rgb(230, 230, 230),
            dim: Color::Rgb(130, 130, 130),
            border: Color::Rgb(100, 100, 100),
            accent: Color::Rgb(255, 255, 255),
            accent2: Color::Rgb(190, 190, 190),
            ok: Color::Rgb(220, 220, 220),
            warn: Color::Rgb(170, 170, 170),
            err: Color::Rgb(255, 255, 255),
            sel: Color::Rgb(55, 55, 55),
            border_type: BorderType::Plain,
        }
    }

}

pub fn parse_color(value: &str) -> Result<Color, String> {
    let hex = value.strip_prefix('#').unwrap_or(value);
    if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(format!("invalid color {value:?}; expected #RRGGBB"));
    }
    let red = u8::from_str_radix(&hex[0..2], 16).map_err(|error| error.to_string())?;
    let green = u8::from_str_radix(&hex[2..4], 16).map_err(|error| error.to_string())?;
    let blue = u8::from_str_radix(&hex[4..6], 16).map_err(|error| error.to_string())?;
    Ok(Color::Rgb(red, green, blue))
}

fn apply_override(target: &mut Color, value: Option<&str>) -> Result<(), String> {
    if let Some(value) = value {
        *target = parse_color(value)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_theme_and_color_overrides_in_precedence_order() {
        let (theme, file) = Theme::from_toml(
            r##"
                [theme]
                name = "nord"
                border = "double"
                accent = "#112233"

                [colors]
                accent = "#445566"
                fg = "#abcdef"
            "##,
        )
        .unwrap();
        assert_eq!(theme.name, "nord");
        assert_eq!(theme.border_type, BorderType::Double);
        assert_eq!(theme.accent, Color::Rgb(0x44, 0x55, 0x66));
        assert_eq!(theme.fg, Color::Rgb(0xab, 0xcd, 0xef));
        assert_eq!(file.theme.accent.as_deref(), Some("#112233"));
    }

    #[test]
    fn rejects_invalid_theme_and_color() {
        assert!(Theme::builtin("not-a-theme").is_err());
        assert!(parse_color("#12xyz0").is_err());
    }
}
