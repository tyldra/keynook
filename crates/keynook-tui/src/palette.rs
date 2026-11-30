use keynook_core::preferences::Accent;

/// How the screen turns styles into terminal codes. The colours stay the terminal's own: the
/// status colours are its palette entries, the quieter tones are mixed from the text and
/// background colours it reports, so they suit any theme, dark or light, and the accent is its
/// cyan unless the person picked another in Settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Palette {
    /// Whether to use colour at all; off for NO_COLOR and dumb terminals.
    pub colors: bool,
    /// Tones mixed from the terminal's colours, when it said what they are.
    pub tones: Option<Tones>,
    pub accent: Accent,
}

impl Palette {
    pub fn plain() -> Self {
        Self {
            colors: false,
            tones: None,
            accent: Accent::Terminal,
        }
    }

    pub fn basic() -> Self {
        Self {
            colors: true,
            tones: None,
            accent: Accent::Terminal,
        }
    }

    /// The foreground code for an accent: a colour checked against the background when the
    /// terminal reported it, else the nearest of its own palette entries.
    pub fn code(&self, accent: Accent) -> String {
        self.tones
            .as_ref()
            .and_then(|tones| {
                tones
                    .accents
                    .iter()
                    .find(|(a, _)| *a == accent)
                    .map(|(_, code)| code.clone())
            })
            .unwrap_or_else(|| ansi(accent).into())
    }

    /// This palette with another accent, its selection and hover tinted to match.
    pub fn with_accent(&self, accent: Accent) -> Self {
        let mut palette = self.clone();
        palette.accent = accent;
        if let Some(tones) = &self.tones {
            palette.tones = Some(Tones::new(
                tones.text,
                tones.background,
                tones.true_color,
                accent,
            ));
        }
        palette
    }
}

/// The terminal palette entry that comes closest.
fn ansi(accent: Accent) -> &'static str {
    match accent {
        Accent::Terminal => "36",
        Accent::Blue => "34",
        Accent::Violet => "35",
        Accent::Pink => "95",
    }
}

/// The colour on a dark background and on a light one; none for the terminal's own.
fn accent_rgb(accent: Accent, on_dark: bool) -> Option<Rgb> {
    match (accent, on_dark) {
        (Accent::Terminal, _) => None,
        (Accent::Blue, true) => Some(Rgb::hex(0x7AA2F7)),
        (Accent::Blue, false) => Some(Rgb::hex(0x2E5BBA)),
        (Accent::Violet, true) => Some(Rgb::hex(0xBB9AF7)),
        (Accent::Violet, false) => Some(Rgb::hex(0x7341C9)),
        (Accent::Pink, true) => Some(Rgb::hex(0xF38BC2)),
        (Accent::Pink, false) => Some(Rgb::hex(0xB8326F)),
    }
}

/// The quiet tones, as SGR parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct Tones {
    pub quiet: String,
    pub line: String,
    pub faint: String,
    pub surface: String,
    pub hover: String,
    pub raised: String,
    pub input: String,
    pub scrim: String,
    pub shadow: String,
    pub accent_soft: String,
    pub warn_soft: String,
    pub danger_soft: String,
    /// Each chosen accent's foreground, readable on this background.
    pub accents: Vec<(Accent, String)>,
    pub text: Rgb,
    pub background: Rgb,
    pub true_color: bool,
}

impl Tones {
    pub fn new(text: Rgb, background: Rgb, true_color: bool, accent: Accent) -> Self {
        let foreground = |amount: f64| background.mixed(text, amount).sgr(false, true_color);
        let on_dark = background.luminance() < text.luminance();
        let mut accents = Vec::new();
        let mut chosen = None;
        for choice in Accent::ALL {
            let Some(colour) = accent_rgb(choice, on_dark) else {
                continue;
            };
            let fixed = colour.readable(background, text);
            if choice == accent {
                chosen = Some(fixed);
            }
            accents.push((choice, fixed.sgr(false, true_color)));
        }
        // The selection and hover lean towards the chosen accent; with the terminal's own,
        // towards the text, since its exact colour isn't known.
        let tint = chosen.unwrap_or(text);
        let amount = if chosen.is_none() { 0.11 } else { 0.2 };
        let back =
            |colour: Rgb, amount: f64| background.mixed(colour, amount).sgr(true, true_color);
        let black = Rgb::hex(0x000000);
        Self {
            quiet: foreground(0.6),
            line: foreground(0.3),
            faint: foreground(0.34),
            surface: back(tint, amount),
            hover: back(tint, amount / 2.0),
            raised: back(text, if on_dark { 0.075 } else { 0.055 }),
            input: back(text, if on_dark { 0.12 } else { 0.085 }),
            scrim: back(black, if on_dark { 0.45 } else { 0.1 }),
            shadow: back(black, if on_dark { 0.7 } else { 0.2 }),
            accent_soft: back(tint, if on_dark { 0.22 } else { 0.12 }),
            warn_soft: back(
                if on_dark {
                    Rgb::hex(0xE5B567)
                } else {
                    Rgb::hex(0x8A5A00)
                },
                if on_dark { 0.16 } else { 0.12 },
            ),
            danger_soft: back(
                if on_dark {
                    Rgb::hex(0xF7768E)
                } else {
                    Rgb::hex(0xC0313F)
                },
                if on_dark { 0.18 } else { 0.1 },
            ),
            accents,
            text,
            background,
            true_color,
        }
    }
}

/// A colour with channels from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgb {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
}

impl Rgb {
    pub fn hex(hex: u32) -> Self {
        Self {
            red: f64::from((hex >> 16) & 0xFF) / 255.0,
            green: f64::from((hex >> 8) & 0xFF) / 255.0,
            blue: f64::from(hex & 0xFF) / 255.0,
        }
    }

    /// Relative luminance, as WCAG defines it.
    pub fn luminance(self) -> f64 {
        let linear = |c: f64| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(self.red) + 0.7152 * linear(self.green) + 0.0722 * linear(self.blue)
    }

    /// The WCAG contrast ratio between this colour and `other`, from 1 to 21.
    pub fn contrast(self, other: Rgb) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// This colour, moved towards `text` until it reads at 4.5:1 on `background`.
    pub fn readable(self, background: Rgb, text: Rgb) -> Rgb {
        let mut colour = self;
        let mut step = 0;
        while colour.contrast(background) < 4.5 && step < 10 {
            step += 1;
            colour = self.mixed(text, f64::from(step) / 10.0);
        }
        colour
    }

    /// This colour moved `amount` of the way to `other`.
    pub fn mixed(self, other: Rgb, amount: f64) -> Rgb {
        Rgb {
            red: self.red + (other.red - self.red) * amount,
            green: self.green + (other.green - self.green) * amount,
            blue: self.blue + (other.blue - self.blue) * amount,
        }
    }

    fn channels(self) -> [i32; 3] {
        [self.red, self.green, self.blue].map(|c| ((c * 255.0).round() as i32).clamp(0, 255))
    }

    /// The SGR parameters that set this colour: 24-bit where the terminal takes it, otherwise
    /// the nearest of the 240 fixed colours every 256-colour terminal has.
    pub fn sgr(self, background: bool, true_color: bool) -> String {
        let lead = if background { "48" } else { "38" };
        let [r, g, b] = self.channels();
        if true_color {
            return format!("{lead};2;{r};{g};{b}");
        }
        format!("{lead};5;{}", nearest_256([r, g, b]))
    }
}

/// The closest colour in the 6×6×6 cube (16–231) or the grey ramp (232–255).
pub fn nearest_256(channels: [i32; 3]) -> i32 {
    let levels = [0, 95, 135, 175, 215, 255];
    let distance = |a: [i32; 3], b: [i32; 3]| (0..3).map(|i| (a[i] - b[i]).pow(2)).sum::<i32>();
    let cube = channels.map(|value| {
        (0..levels.len())
            .min_by_key(|&i| (levels[i] - value).abs())
            .unwrap_or(0)
    });
    let cube_colour = cube.map(|i| levels[i]);
    let average = channels.iter().sum::<i32>() / 3;
    let grey = ((average - 8) / 10).clamp(0, 23);
    let grey_level = 8 + grey * 10;
    if distance(channels, [grey_level; 3]) < distance(channels, cube_colour) {
        return 232 + grey;
    }
    16 + 36 * cube[0] as i32 + 6 * cube[1] as i32 + cube[2] as i32
}

/// The terminal's answers to "what are your text and background colours" (OSC 10 and 11).
pub mod color_report {
    use super::Rgb;

    /// The questions, then a device-attributes request. Terminals answer in order, and every
    /// terminal answers the last one, so its answer marks the end of the reply.
    pub const REQUEST: &str = "\u{1B}]10;?\u{1B}\\\u{1B}]11;?\u{1B}\\\u{1B}[c";

    /// Whether the device-attributes answer, ESC [ ? … c, has arrived.
    pub fn is_complete(bytes: &[u8]) -> bool {
        let text = String::from_utf8_lossy(bytes);
        text.find("\u{1B}[?")
            .is_some_and(|start| text[start..].contains('c'))
    }

    /// The text and background colours, when the terminal reported both.
    pub fn parse(bytes: &[u8]) -> Option<(Rgb, Rgb)> {
        let text = String::from_utf8_lossy(bytes);
        Some((colour_after("]10;", &text)?, colour_after("]11;", &text)?))
    }

    /// Reads "rgb:RRRR/GGGG/BBBB", with one to four hex digits per channel.
    fn colour_after(marker: &str, text: &str) -> Option<Rgb> {
        let start = text.find(&format!("{marker}rgb:"))? + marker.len() + 4;
        let rest: String = text[start..]
            .chars()
            .take_while(|c| c.is_ascii_hexdigit() || *c == '/')
            .collect();
        let values: Vec<f64> = rest
            .split('/')
            .take(3)
            .filter_map(|digits| {
                if !(1..=4).contains(&digits.len()) {
                    return None;
                }
                let value = u32::from_str_radix(digits, 16).ok()?;
                Some(f64::from(value) / f64::from((1u32 << (4 * digits.len())) - 1))
            })
            .collect();
        (values.len() == 3).then(|| Rgb {
            red: values[0],
            green: values[1],
            blue: values[2],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_terminals_colour_report() {
        let reply = b"\x1b]10;rgb:d4d4/d4d4/d4d4\x1b\\\x1b]11;rgb:14/14/14\x07\x1b[?62;22c";
        assert!(color_report::is_complete(reply));
        let (text, background) = color_report::parse(reply).unwrap();
        assert!((text.red - 0.831).abs() < 0.01 && (background.blue - 0.078).abs() < 0.01);
    }

    #[test]
    fn accents_are_readable_on_dark_and_light() {
        for (text, background) in [(0xD4D4D4, 0x141414), (0x1F1F1F, 0xFAFAF9)] {
            let (text, background) = (Rgb::hex(text), Rgb::hex(background));
            let on_dark = background.luminance() < text.luminance();
            for accent in [Accent::Blue, Accent::Violet, Accent::Pink] {
                let colour = accent_rgb(accent, on_dark)
                    .unwrap()
                    .readable(background, text);
                assert!(colour.contrast(background) >= 4.5, "{accent:?}");
            }
        }
    }

    #[test]
    fn the_256_colour_fallback_picks_the_nearest() {
        assert_eq!(nearest_256([0, 0, 0]), 16);
        assert_eq!(nearest_256([255, 255, 255]), 231);
        assert_eq!(nearest_256([128, 128, 128]), 244);
    }
}
