use std::{collections::HashSet, sync::LazyLock};

use serde::{Deserialize, Serialize};

pub type Rgb = [u8; 3];
pub const DEFAULT_ID: &str = "Forest";
pub const FILE_LIMIT: u64 = 64 * 1024;
const VERSION: u8 = 1;
const WHITE: Rgb = [255; 3];
const BLACK: Rgb = [0; 3];
const TEXT_CONTRAST: f64 = 4.5;
const UI_CONTRAST: f64 = 3.0;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Definition {
    version: u8,
    pub id: String,
    pub name: String,
    pub seed: Rgb,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tint: Option<Rgb>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    anchor: Option<Rgb>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    light: Option<ModeColors>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dark: Option<ModeColors>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct States {
    pub fill: Rgb,
    pub hover: Rgb,
    pub pressed: Rgb,
    pub disabled: Rgb,
    pub text: Rgb,
    pub disabled_text: Rgb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Feature {
    pub surface: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    pub detail_fill: Rgb,
    pub detail_border: Rgb,
    pub accent: Rgb,
    pub control: States,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModeColors {
    pub background: Rgb,
    pub surface: Rgb,
    pub field: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    pub border: Rgb,
    pub field_border: Rgb,
    pub focus: Rgb,
    pub link: Rgb,
    pub error: Rgb,
    pub accent: Rgb,
    pub selection: Rgb,
    pub control: States,
    pub primary: States,
    pub navigation: States,
    pub study: Feature,
    pub rest: Feature,
}

impl Definition {
    pub fn new(name: String, seed: Rgb) -> Self {
        Self {
            version: VERSION,
            id: uuid::Uuid::new_v4().to_string(),
            name,
            seed,
            tint: None,
            anchor: None,
            light: None,
            dark: None,
        }
    }

    pub fn set_seed(&mut self, seed: Rgb) {
        if seed != self.seed {
            self.seed = seed;
            self.tint = None;
            self.anchor = None;
            self.light = None;
            self.dark = None;
        }
    }

    pub fn assign_new_id(&mut self) {
        self.id = uuid::Uuid::new_v4().to_string();
    }

    pub fn colors(&self, dark: bool, accent: Rgb) -> ModeColors {
        let definition = if dark { self.dark } else { self.light };
        let mut colors = definition.unwrap_or_else(|| {
            generate(
                dark,
                self.seed,
                self.tint.unwrap_or(self.seed),
                self.anchor
                    .unwrap_or_else(|| mix([25, 29, 34], self.seed, 24)),
            )
        });
        if accent != self.seed {
            colors.apply_accent(accent);
        }
        colors
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.version != VERSION {
            return Err("This theme file uses an unsupported version.");
        }
        if self.id.is_empty()
            || self.id.len() > 64
            || !self
                .id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            return Err("Theme IDs must use 1 to 64 letters, digits, hyphens, or underscores.");
        }
        if self.name.trim() != self.name
            || self.name.is_empty()
            || self.name.chars().count() > 48
            || self.name.chars().any(char::is_control)
        {
            return Err("Enter a theme name with 1 to 48 characters.");
        }
        for dark in [false, true] {
            if !self.colors(dark, self.seed).readable() {
                return Err(if dark {
                    "The dark theme has colors without enough contrast."
                } else {
                    "The light theme has colors without enough contrast."
                });
            }
        }
        Ok(())
    }
}

static BUILT_INS: LazyLock<Vec<Definition>> = LazyLock::new(|| {
    let definitions: Vec<Definition> =
        serde_json::from_str(include_str!("../assets/themes/presets.json"))
            .expect("valid bundled theme definitions");
    let mut ids = HashSet::new();
    for definition in &definitions {
        definition.validate().expect("valid bundled theme colors");
        assert!(
            ids.insert(definition.id.to_ascii_lowercase()),
            "unique bundled theme ID"
        );
    }
    definitions
});

pub struct Registry<'a> {
    custom: &'a [Definition],
}

impl<'a> Registry<'a> {
    pub fn new(custom: &'a [Definition]) -> Self {
        Self { custom }
    }

    pub fn entries(&self) -> impl Iterator<Item = (&'a Definition, bool)> {
        BUILT_INS
            .iter()
            .map(|theme| (theme, true))
            .chain(self.custom.iter().map(|theme| (theme, false)))
    }

    pub fn get(&self, id: &str) -> Option<&'a Definition> {
        self.entries()
            .find_map(|(theme, _)| (theme.id == id).then_some(theme))
    }

    pub fn contains_id(&self, id: &str) -> bool {
        self.entries()
            .any(|(theme, _)| theme.id.eq_ignore_ascii_case(id))
    }

    pub fn selected(&self, id: &str) -> &'a Definition {
        self.get(id).unwrap_or_else(|| Self::default_theme())
    }

    pub fn default_theme() -> &'static Definition {
        BUILT_INS
            .iter()
            .find(|theme| theme.id == DEFAULT_ID)
            .expect("default theme")
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        let mut ids: HashSet<_> = BUILT_INS
            .iter()
            .map(|theme| theme.id.to_ascii_lowercase())
            .collect();
        for theme in self.custom {
            theme.validate()?;
            if !ids.insert(theme.id.to_ascii_lowercase()) {
                return Err("A theme with this ID already exists.");
            }
        }
        Ok(())
    }
}

impl ModeColors {
    fn apply_accent(&mut self, seed: Rgb) {
        self.accent = fit(
            seed,
            self.text,
            &[self.background, self.surface],
            UI_CONTRAST,
        );
        self.primary = states(seed, contrast_ink(seed), self.surface, self.text);
        for feature in [&mut self.study, &mut self.rest] {
            feature.accent = fit(seed, feature.text, &[feature.surface], UI_CONTRAST);
        }
    }

    fn readable(&self) -> bool {
        let content = [self.background, self.surface];
        [self.text, self.muted, self.link, self.error]
            .into_iter()
            .all(|ink| has_contrast(ink, &content, TEXT_CONTRAST))
            && has_contrast(self.text, &[self.field, self.selection], TEXT_CONTRAST)
            && has_contrast(
                self.field_border,
                &[self.field, self.surface, self.control.fill],
                UI_CONTRAST,
            )
            && has_contrast(
                self.focus,
                &[self.field, self.surface, self.background],
                UI_CONTRAST,
            )
            && has_contrast(self.accent, &content, UI_CONTRAST)
            && [self.control, self.primary, self.navigation]
                .into_iter()
                .all(States::readable)
            && has_contrast(
                self.focus,
                &[self.control.fill, self.control.hover, self.control.pressed],
                UI_CONTRAST,
            )
            && [self.study, self.rest].into_iter().all(|feature| {
                has_contrast(feature.text, &[feature.surface], TEXT_CONTRAST)
                    && has_contrast(feature.muted, &[feature.surface], TEXT_CONTRAST)
                    && has_contrast(feature.accent, &[feature.surface], UI_CONTRAST)
                    && feature.control.readable()
            })
    }
}

impl States {
    fn readable(self) -> bool {
        has_contrast(
            self.text,
            &[self.fill, self.hover, self.pressed],
            TEXT_CONTRAST,
        ) && has_contrast(self.disabled_text, &[self.disabled], TEXT_CONTRAST)
    }
}

fn generate(dark: bool, seed: Rgb, tint: Rgb, anchor: Rgb) -> ModeColors {
    let (base, surface, field, text, muted, error) = if dark {
        (
            [19, 23, 24],
            [29, 35, 36],
            [23, 28, 28],
            [237, 241, 245],
            [184, 193, 201],
            [255, 166, 158],
        )
    } else {
        (
            [245, 247, 247],
            WHITE,
            WHITE,
            [28, 36, 34],
            [77, 86, 81],
            [158, 42, 39],
        )
    };
    let background = mix(base, tint, if dark { 6 } else { 3 });
    let surface = mix(surface, tint, if dark { 9 } else { 1 });
    let field = mix(field, tint, if dark { 8 } else { 3 });
    let content = [background, surface];
    let content_text = contrast_ink(surface);
    let text = fit(
        mix(text, tint, 5),
        content_text,
        &[background, surface, field],
        TEXT_CONTRAST,
    );
    let muted = fit(mix(muted, tint, 9), text, &content, TEXT_CONTRAST);
    let control = states(mix(surface, tint, 3), text, surface, text);
    let focus = fit(
        mix(text, tint, 33),
        content_text,
        &[
            background,
            surface,
            field,
            control.fill,
            control.hover,
            control.pressed,
        ],
        UI_CONTRAST,
    );
    let selection = fit(
        mix(surface, tint, if dark { 35 } else { 21 }),
        surface,
        &[text],
        TEXT_CONTRAST,
    );
    let rail = if dark { anchor } else { mix(WHITE, tint, 3) };
    let nav_ink = if dark {
        fit([238, 244, 248], contrast_ink(rail), &[rail], TEXT_CONTRAST)
    } else {
        text
    };
    let mut navigation = states(rail, nav_ink, surface, text);
    navigation.hover = fit(mix(rail, tint, 18), rail, &[nav_ink], TEXT_CONTRAST);
    navigation.pressed = fit(mix(rail, tint, 31), rail, &[nav_ink], TEXT_CONTRAST);
    let feature = |surface: Rgb| {
        let text = contrast_ink(surface);
        let muted = fit(mix(surface, text, 80), text, &[surface], TEXT_CONTRAST);
        Feature {
            surface,
            text,
            muted,
            detail_fill: mix(surface, text, 7),
            detail_border: mix(surface, text, 19),
            accent: seed,
            control: states(mix(surface, text, 9), text, surface, text),
        }
    };
    let mut colors = ModeColors {
        background,
        surface,
        field,
        text,
        muted,
        control,
        focus,
        selection,
        navigation,
        border: mix(surface, tint, if dark { 30 } else { 18 }),
        field_border: fit(
            mix(surface, text, 45),
            text,
            &[field, surface, control.fill],
            UI_CONTRAST,
        ),
        link: fit(
            if dark { mix(text, tint, 36) } else { anchor },
            text,
            &content,
            TEXT_CONTRAST,
        ),
        error,
        accent: seed,
        primary: control,
        study: feature(mix(anchor, tint, 24)),
        rest: feature(mix(anchor, [60, 118, 150], 33)),
    };
    colors.apply_accent(seed);
    colors
}

pub fn states(fill: Rgb, text: Rgb, surface: Rgb, surface_text: Rgb) -> States {
    let opposite = contrast_ink(text);
    let fill = fit(fill, opposite, &[text], TEXT_CONTRAST);
    let state = |amount| {
        let toward = mix(fill, text, amount);
        if has_contrast(toward, &[text], TEXT_CONTRAST) {
            toward
        } else {
            fit(
                mix(fill, opposite, amount * 2),
                opposite,
                &[text],
                TEXT_CONTRAST,
            )
        }
    };
    let disabled = mix(surface, surface_text, 8);
    States {
        fill,
        hover: state(7),
        pressed: state(13),
        disabled,
        text,
        disabled_text: fit(
            mix(disabled, surface_text, 65),
            contrast_ink(disabled),
            &[disabled],
            TEXT_CONTRAST,
        ),
    }
}

pub fn mix(base: Rgb, tint: Rgb, percent: u16) -> Rgb {
    std::array::from_fn(|i| {
        ((u16::from(base[i]) * (100 - percent) + u16::from(tint[i]) * percent + 50) / 100) as u8
    })
}

fn luminance(color: Rgb) -> f64 {
    let linear = color.map(|channel| {
        let value = f64::from(channel) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]
}

fn has_contrast(color: Rgb, backgrounds: &[Rgb], target: f64) -> bool {
    let color = luminance(color);
    backgrounds.iter().all(|&background| {
        let background = luminance(background);
        (color.max(background) + 0.05) / (color.min(background) + 0.05) >= target
    })
}

pub fn contrast_ink(color: Rgb) -> Rgb {
    if luminance(color) > 0.17912878 {
        BLACK
    } else {
        WHITE
    }
}

pub fn distinguishable(color: Rgb, background: Rgb) -> bool {
    has_contrast(color, &[background], UI_CONTRAST)
}

fn fit(color: Rgb, fallback: Rgb, backgrounds: &[Rgb], target: f64) -> Rgb {
    (0..=100)
        .step_by(5)
        .map(|amount| mix(color, fallback, amount))
        .find(|&candidate| has_contrast(candidate, backgrounds, target))
        .unwrap_or(fallback)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_and_generated_themes_keep_both_modes_readable() {
        assert!(Registry::new(&[]).entries().count() >= 6);
        for red in [0, 63, 127, 191, 255] {
            for green in [0, 63, 127, 191, 255] {
                for blue in [0, 63, 127, 191, 255] {
                    let seed = [red, green, blue];
                    let definition = Definition::new("Contrast check".into(), seed);
                    for dark in [false, true] {
                        let colors = definition.colors(dark, seed);
                        assert!(colors.readable(), "seed {seed:?}, dark {dark}");
                    }
                }
            }
        }
    }

    #[test]
    fn explicit_colors_are_validated_and_seed_changes_regenerate_them() {
        let mut definition = Definition::new("Example".into(), [70, 90, 180]);
        definition.light = Some(definition.colors(false, definition.seed));
        let mut colors = definition.light.unwrap();
        colors.text = colors.surface;
        definition.light = Some(colors);
        assert_eq!(
            definition.validate(),
            Err("The light theme has colors without enough contrast.")
        );
        definition.set_seed([198, 60, 91]);
        assert!(definition.validate().is_ok());
        let original = definition.colors(true, definition.seed);
        let overridden = definition.colors(true, [16, 173, 132]);
        assert_eq!(overridden.surface, original.surface);
        assert_ne!(overridden.primary.fill, original.primary.fill);
        assert!(overridden.readable());
        let mut duplicate = definition.clone();
        duplicate.id = DEFAULT_ID.to_ascii_lowercase();
        assert_eq!(
            Registry::new(&[duplicate]).validate(),
            Err("A theme with this ID already exists.")
        );
    }
}
