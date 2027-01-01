//! Screen geometry and styling mirror the web UI's 1920×1080 / 16px-rem layout.
use crate::{
    i18n::Language,
    model::{App, BACKGROUNDS, CATEGORIES, ClockStyle, Input, InputMode, detected_input_icon},
    renderer::{Color, Draw, TextStyle, WHITE},
    state::{
        AMBIENT_ROW, APP_MANAGER_ROW, APP_SORTING_ROW, APP_UPDATES_ROW, APPS_COLUMNS, AmbientSpot,
        BACK_RECENTS_ROW, Control, DAY_NIGHT_ROW, DIM_OTHERS_ROW, DRAWER_TOOLBAR_ROW,
        GLASS_CLOCK_ROW, HOLIDAY_REMINDERS_ROW, HOLIDAYS_ROW, HOME_FADE_LEFT, HOME_FADE_RIGHT,
        HOME_STRIP_LEFT, HOME_STRIP_RIGHT, HOME_TILE_PITCH, HOME_TILE_WIDTH, KEYS, LANDING_DROP,
        LANDING_ROW, MORE_APPS_ROW, MUSIC_ROW, Overlay, PIXEL_SHIFT_ROW, POWER_ON_ROW, Page,
        QUICK_PANEL_ROW, Rect, SPOTLIGHT_FIRST_ROW, SPOTLIGHT_LAYOUT_ROW, SPOTLIGHT_ROW,
        SPOTLIGHT_ROWS_ROW, SYSTEM_SECTION, State, Subpage, TILE_LIFT_ROW, Target, TextField,
        UI_SOUND_LEVEL_ROW, UI_SOUND_OUTPUT_ROW, UI_SOUNDS_ROW, WALLPAPER_TINT_ROW,
        WEATHER_EFFECTS_ROW, WIDGETS_SECTION,
    },
    weather::{self, Unit},
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use time::OffsetDateTime;

const MAIN_TOP: f32 = 108.8;
const FACE_HEIGHT: f32 = 154.4;
const GRID_PITCH: f32 = 296.4;
const RECENTS_BACKDROP_OPACITY: f32 = 0.86;

#[path = "recents-view.rs"]
mod recents_view;

pub struct Assets {
    pub root: PathBuf,
    pub version: String,
    pub metrics: BTreeMap<String, crate::font_metrics::Advances>,
    pub artwork: crate::app_artwork::Service,
}
impl Assets {
    pub fn load(root: PathBuf, webos: bool) -> Result<Self, String> {
        let load = |file: &str| {
            std::fs::read(root.join(file))
                .map_err(|e| format!("Native assets are missing: {e}. Run pnpm assets."))
        };
        // Generated artwork may outlive a binary rebuild; version the running app, not the assets.
        let version = env!("CARGO_PKG_VERSION").to_owned();
        let metrics =
            serde_json::from_slice(&load("font-metrics.json")?).map_err(|e| e.to_string())?;
        Ok(Self {
            root,
            version,
            metrics,
            artwork: crate::app_artwork::Service::new(webos),
        })
    }
    fn path(&self, path: impl AsRef<Path>) -> String {
        self.root.join(path).to_string_lossy().into_owned()
    }

    /// The wallpaper as drawn: the plain photo, then (when the gradient is on) the shaded
    /// one over it at the chosen strength. Strong is the shaded image alone.
    pub fn background(&self, state: &State, id: &str) -> (String, Option<(String, f32)>) {
        let (plain, shaded) = if let Some(item) = state.wallpapers.iter().find(|item| item.id == id)
        {
            (item.unshaded_image(), item.image())
        } else {
            let id = if BACKGROUNDS.iter().any(|(known, _)| *known == id) {
                id
            } else {
                "dunes"
            };
            (
                self.path(format!("wallpapers/{id}-plain.jpg")),
                self.path(format!("wallpapers/{id}.jpg")),
            )
        };
        if !state.preferences.wallpaper_gradient {
            return (plain, None);
        }
        let amount = state.preferences.gradient_strength.amount();
        // Older uploads kept only the shaded image; it is shown as it is.
        if amount >= 1. || plain == shaded {
            (shaded, None)
        } else {
            (plain, Some((shaded, amount)))
        }
    }

    fn width(&self, value: &str, style: TextStyle) -> f32 {
        let key = format!(
            "{}{}",
            if style.size >= 32. { "display-" } else { "" },
            style.weight
        );
        let advances = self.metrics.get(&key);
        let fallback = self.metrics.get(if style.weight >= 500 {
            "fallback-500"
        } else {
            "fallback-400"
        });
        value
            .chars()
            .map(|c| {
                (advances
                    .and_then(|a| a.get(&c))
                    .or_else(|| fallback.and_then(|a| a.get(&c)))
                    .copied()
                    .unwrap_or(if c == ' ' { 0.28 } else { 0.53 })
                    + style.tracking)
                    * style.size
            })
            .sum()
    }

    fn fit_text(&self, value: &str, mut style: TextStyle, width: f32) -> TextStyle {
        // Leave a pixel for floating-point differences from the renderer's
        // font advances. Re-measure if shrinking crosses the display-font
        // threshold at 32px, where a different optical font is selected.
        let available = width - 1.;
        for _ in 0..2 {
            let measured = self.width(value, style);
            if measured <= available {
                break;
            }
            style.size *= available / measured;
        }
        style
    }

    /// One line in `width`: shrink down to `min` px, then cut with an ellipsis.
    fn fit_line(&self, value: &str, style: TextStyle, width: f32, min: f32) -> (String, TextStyle) {
        let mut style = self.fit_text(value, style, width);
        if style.size >= min {
            return (value.into(), style);
        }
        style.size = min;
        let mut chars: Vec<char> = value.chars().collect();
        let mut line = value.to_owned();
        while !chars.is_empty() && self.width(&line, style) > width - 1. {
            chars.pop();
            line = format!("{}…", chars.iter().collect::<String>().trim_end());
        }
        (line, style)
    }

    fn lines(&self, value: &str, style: TextStyle, width: f32) -> usize {
        let key = format!(
            "{}{}",
            if style.size >= 32. { "display-" } else { "" },
            style.weight
        );
        let advances = self.metrics.get(&key);
        let fallback = self.metrics.get(if style.weight >= 500 {
            "fallback-500"
        } else {
            "fallback-400"
        });
        let advance = |c: char| {
            (advances
                .and_then(|a| a.get(&c))
                .or_else(|| fallback.and_then(|a| a.get(&c)))
                .copied()
                .unwrap_or(if c == ' ' { 0.28 } else { 0.53 })
                + style.tracking)
                * style.size
        };
        let mut lines = 1;
        let mut used = 0.;
        for word in value.split_inclusive(char::is_whitespace) {
            let w: f32 = word.chars().map(advance).sum();
            if used > 0. && used + w > width {
                lines += 1;
                used = 0.;
            }
            for c in word.chars() {
                if c == '\n' {
                    lines += 1;
                    used = 0.;
                    continue;
                }
                let w = advance(c);
                if used > 0. && used + w > width {
                    lines += 1;
                    used = 0.;
                }
                used += w;
            }
        }
        lines
    }
}

pub struct Scene {
    pub draw: Vec<Draw>,
    pub controls: Vec<Control>,
    pub modal: Option<Rect>,
}
impl Scene {
    fn new() -> Self {
        Self {
            draw: Vec::new(),
            controls: Vec::new(),
            modal: None,
        }
    }
    fn shape(&mut self, rect: Rect, radius: f32, fill: Color) {
        self.draw.push(Draw::Shape(rect, radius, 0., fill));
    }
    fn border(&mut self, rect: Rect, radius: f32, width: f32, color: Color) {
        self.draw.push(Draw::Shape(rect, radius, width, color));
    }
    fn text(
        &mut self,
        text: impl Into<String>,
        rect: Rect,
        style: TextStyle,
        color: Color,
        center: bool,
    ) {
        self.draw
            .push(Draw::Text(text.into(), rect, style, color, center));
    }
    fn image(&mut self, path: String, rect: Rect, radius: f32, contain: bool) {
        self.draw.push(Draw::Image(path, rect, radius, contain));
    }
    fn icon(&mut self, assets: &Assets, name: &str, rect: Rect, color: Color) {
        self.draw.push(Draw::TintedImage(
            assets.path(format!("ui-icons/{name}.lvec")),
            rect,
            0.,
            true,
            color,
        ));
    }
    fn control(&mut self, target: Target, rect: Rect, scrollable: bool) {
        self.controls.push(Control {
            target,
            rect,
            scrollable,
        });
    }
    /// The app tile's focus ring: a dark gap inside a white ring, so it stands out on
    /// light tiles as well as dark ones.
    fn tile_ring(&mut self, rect: Rect, radius: f32) {
        self.border(rect.inset(-11.), radius + 11., 3.5, c(0xffffff, 0.12));
        self.border(rect.inset(-4.), radius + 4., 4., c(0x0b0d12, 0.92));
        self.border(rect.inset(-8.), radius + 8., 4., c(0xf5f5f5, 1.));
    }
    fn ring(&mut self, rect: Rect, radius: f32) {
        self.border(rect.inset(-6.9), radius + 6.9, 3.7, c(0xffffff, 0.10));
        self.border(rect.inset(-3.2), radius + 3.2, 3.2, c(0xf0f0f0, 1.));
    }
    fn shadow(&mut self, rect: Rect, radius: f32, blur: f32, y: f32, alpha: f32) {
        self.draw.push(Draw::Shadow(
            Rect::new(rect.x, rect.y + y, rect.w, rect.h),
            radius,
            blur,
            c(0, alpha),
        ));
    }
    fn pill(&mut self, rect: Rect, focused: bool, selected: bool) {
        self.shadow(rect, rect.h / 2., 18., 4., 0.06);
        if focused {
            self.draw.push(Draw::RoundedGradient(
                rect,
                rect.h / 2.,
                c(0xfafafa, 1.),
                c(0xe5e5e5, 1.),
            ));
        } else {
            self.shape(
                rect,
                rect.h / 2.,
                if selected {
                    c(0x303438, 1.)
                } else {
                    c(0x171c20, 0.72)
                },
            );
            self.border(rect, rect.h / 2., 1., c(0xffffff, 0.07));
        }
    }
    fn fade(&mut self, from: usize, alpha: f32, brightness: f32) {
        self.fade_range(from, self.draw.len(), alpha, brightness);
    }

    /// Moves a span of draws down by `dy` (up when negative). Clips and edge fades stay put.
    fn shift_range(&mut self, from: usize, to: usize, dy: f32) {
        for draw in &mut self.draw[from..to] {
            match draw {
                Draw::Shape(rect, ..)
                | Draw::Rotated(rect, ..)
                | Draw::RoundedGradient(rect, ..)
                | Draw::Shadow(rect, ..)
                | Draw::Text(_, rect, ..)
                | Draw::Image(_, rect, ..)
                | Draw::TintedImage(_, rect, ..)
                | Draw::AppImage(_, rect, ..) => rect.y += dy,
                Draw::Clip(_) | Draw::EdgeFade(_) | Draw::EdgeFadeX(_) | Draw::Gray(_) => {}
            }
        }
    }

    /// Moves a span of draws right by `dx` (left when negative). Clips and edge fades stay put.
    fn shift_range_x(&mut self, from: usize, to: usize, dx: f32) {
        for draw in &mut self.draw[from..to] {
            match draw {
                Draw::Shape(rect, ..)
                | Draw::Rotated(rect, ..)
                | Draw::RoundedGradient(rect, ..)
                | Draw::Shadow(rect, ..)
                | Draw::Text(_, rect, ..)
                | Draw::Image(_, rect, ..)
                | Draw::TintedImage(_, rect, ..)
                | Draw::AppImage(_, rect, ..) => rect.x += dx,
                Draw::Clip(_) | Draw::EdgeFade(_) | Draw::EdgeFadeX(_) | Draw::Gray(_) => {}
            }
        }
    }

    fn fade_range(&mut self, from: usize, to: usize, alpha: f32, brightness: f32) {
        for draw in &mut self.draw[from..to] {
            let apply = |color: &mut Color| {
                for channel in &mut color[..3] {
                    *channel *= brightness;
                }
                color[3] *= alpha;
            };
            match draw {
                Draw::Shape(_, _, _, color)
                | Draw::Rotated(_, _, _, color)
                | Draw::Shadow(_, _, _, color)
                | Draw::Text(_, _, _, color, _)
                | Draw::TintedImage(_, _, _, _, color)
                | Draw::AppImage(_, _, _, color) => apply(color),
                Draw::RoundedGradient(_, _, a, b) => {
                    apply(a);
                    apply(b);
                }
                Draw::Image(path, rect, radius, contain) => {
                    *draw = Draw::TintedImage(
                        path.clone(),
                        *rect,
                        *radius,
                        *contain,
                        [brightness, brightness, brightness, alpha],
                    );
                }
                Draw::Clip(_) | Draw::EdgeFade(_) | Draw::EdgeFadeX(_) | Draw::Gray(_) => {}
            }
        }
    }
}

/// The strings a companion dialog shows around its QR code, as message keys.
struct Companion {
    title: &'static str,
    keep_open: &'static str,
    private: &'static str,
    error: &'static str,
    starting: &'static str,
}

fn wallpaper_upload(out: &mut Scene, state: &State, assets: &Assets) {
    companion(
        out,
        state,
        assets,
        state.wallpaper_upload.as_ref(),
        Companion {
            title: "uploadWallpaper",
            keep_open: "wallpaperUploadKeepOpen",
            private: "wallpaperUploadPrivate",
            error: "wallpaperUploadError",
            starting: "wallpaperUploadStarting",
        },
    );
}

fn app_manager(out: &mut Scene, state: &State, assets: &Assets) {
    companion(
        out,
        state,
        assets,
        state.app_manager.as_ref(),
        Companion {
            title: "manageApps",
            keep_open: "appManagerKeepOpen",
            private: "appManagerPrivate",
            error: "appManagerError",
            starting: "appManagerStarting",
        },
    );
}

fn tile_editor(out: &mut Scene, state: &State, assets: &Assets) {
    companion(
        out,
        state,
        assets,
        state.tile_editor.as_ref(),
        Companion {
            title: "editTilesElsewhere",
            keep_open: "tileEditorKeepOpen",
            private: "tileEditorPrivate",
            error: "tileEditorError",
            starting: "tileEditorStarting",
        },
    );
}

/// A QR code and address for a page on the owner's phone or computer, with a Close button.
fn companion(
    out: &mut Scene,
    state: &State,
    assets: &Assets,
    session: Option<&Result<crate::companion::Session, String>>,
    strings: Companion,
) {
    let language = state.preferences.language;
    let panel = Rect::new(520., 144., 880., 816.);
    out.modal = Some(panel);
    out.shadow(panel, 24., 40., 12., 0.3);
    out.shape(panel, 24., c(0x1b2023, 1.));
    out.border(panel, 24., 1., c(0xffffff, 0.09));
    out.text(
        language.t(strings.title),
        Rect::new(584., 198., 752., 48.),
        text(32., 550, -0.02),
        WHITE,
        true,
    );
    out.text(
        language.t("wallpaperUploadHint"),
        Rect::new(604., 264., 712., 32.),
        text(19., 400, 0.).leading(1.5),
        c(0xffffff, 0.65),
        true,
    );
    match session {
        Some(Ok(session)) => {
            let scale = (336. / (session.qr_size + 8) as f32).floor();
            let size = (session.qr_size + 8) as f32 * scale;
            let x = (1920. - size) / 2.;
            let y = 310.;
            // Invert the normal QR polarity to blend into the dark modal, while
            // retaining a high-contrast foreground and the full quiet zone.
            let background = c(0x1b2023, 1.);
            let modules = c(0xf5f4ef, 1.);
            out.shape(Rect::new(x, y, size, size), 0., background);
            for row in 0..session.qr_size {
                // Merge contiguous modules so QR rendering stays a few hundred quads.
                let mut column = 0;
                while column < session.qr_size {
                    let mark_start = (session.qr_size - 11) / 2;
                    let in_mark = (mark_start..mark_start + 11).contains(&row)
                        && (mark_start..mark_start + 11).contains(&column);
                    if in_mark {
                        column += 1;
                        continue;
                    }
                    if !session.qr[(row * session.qr_size + column) as usize] {
                        column += 1;
                        continue;
                    }
                    let start = column;
                    while column < session.qr_size {
                        let in_mark = (mark_start..mark_start + 11).contains(&row)
                            && (mark_start..mark_start + 11).contains(&column);
                        if in_mark || !session.qr[(row * session.qr_size + column) as usize] {
                            break;
                        }
                        column += 1;
                    }
                    out.shape(
                        Rect::new(
                            x + (start + 4) as f32 * scale,
                            y + (row + 4) as f32 * scale,
                            (column - start) as f32 * scale,
                            scale,
                        ),
                        0.,
                        modules,
                    );
                }
            }
            let mark_start = (session.qr_size - 11) / 2;
            let mark_plate = Rect::new(
                x + (mark_start + 4) as f32 * scale,
                y + (mark_start + 4) as f32 * scale,
                11. * scale,
                11. * scale,
            );
            out.shape(mark_plate, 1.1 * scale, background);
            let mark = Rect::new(
                mark_plate.x + 1.25 * scale,
                mark_plate.y + 1.25 * scale,
                8.5 * scale,
                8.5 * scale,
            );
            out.icon(assets, "luma-mark", mark, WHITE);
            out.text(
                language.t("wallpaperUploadBrowser"),
                Rect::new(604., 670., 712., 32.),
                text(19., 400, 0.).leading(1.5),
                c(0xffffff, 0.65),
                true,
            );
            let display_url = session.url.trim_end_matches('/');
            out.text(
                display_url,
                Rect::new(568., 716., 784., 36.),
                assets.fit_text(display_url, text(26., 600, 0.), 784.),
                WHITE,
                true,
            );
            out.text(
                language.t(strings.keep_open),
                Rect::new(604., 766., 712., 52.),
                text(16., 400, 0.).leading(1.4),
                c(0xffffff, 0.75),
                true,
            );
            out.text(
                language.t(strings.private),
                Rect::new(604., 820., 712., 22.),
                text(15., 400, 0.),
                c(0xffffff, 0.5),
                true,
            );
        }
        result => {
            let key = if result.is_some() {
                strings.error
            } else {
                strings.starting
            };
            out.text(
                language.t(key),
                Rect::new(604., 470., 712., 90.),
                text(22., 450, 0.).leading(1.5),
                c(0xffffff, 0.75),
                true,
            );
        }
    }
    let close = Rect::new(812., 862., 296., 56.);
    out.pill(close, state.focus == Target::CloseDialog, false);
    out.text(
        language.t("close"),
        Rect::new(close.x, close.y + 15., close.w, 28.),
        text(20., 550, 0.),
        c(0x171c20, 1.),
        true,
    );
    out.control(Target::CloseDialog, close, false);
}

fn c(rgb: u32, alpha: f32) -> Color {
    [
        ((rgb >> 16) & 255) as f32 / 255.,
        ((rgb >> 8) & 255) as f32 / 255.,
        (rgb & 255) as f32 / 255.,
        alpha,
    ]
}
fn text(size: f32, weight: u16, tracking: f32) -> TextStyle {
    TextStyle::new(size).weight(weight).tracking(tracking)
}

pub struct Navigation {
    #[allow(dead_code)]
    pub surface: Rect,
    pub items: [Rect; 3],
}
pub fn navigation(assets: &Assets, language: Language) -> Navigation {
    let widths = ["home", "apps", "settings"]
        .map(|key| (assets.width(language.t(key), text(20.8, 550, -0.02)) + 46.4).max(99.2));
    let width = widths.iter().sum::<f32>() + 25.6 + 19.6;
    let mut x = (1920. - width) / 2. + 9.8;
    let items = widths.map(|width| {
        let rect = Rect::new(x, 52.3, width, 49.);
        x += width + 12.8;
        rect
    });
    Navigation {
        surface: Rect::new((1920. - width) / 2., 42.5, width, 68.6),
        items,
    }
}

/// Fully shown Recents is drawn instead of the page, which is then not part of the scene.
pub fn recents_replaces_page(state: &State) -> bool {
    state.recents_open() && state.recents.visibility == 1.
}

pub fn scene_with_pill(
    state: &State,
    assets: &Assets,
    pill_x: f32,
    pill_width: f32,
    now: OffsetDateTime,
) -> Scene {
    let mut out = Scene::new();
    let screen = Rect::new(0., 0., 1920., 1080.);
    // Settings and the app drawer: the wallpaper soft or dimmed behind them (1.31.0). Fully
    // in, the soft copy is drawn in place of the wallpaper and its weather.
    let backdrop_mix = state.backdrop_mix();
    let soft_copy = (state.preferences.menu_backdrop == crate::model::MenuBackdrop::Blurred)
        .then(|| {
            let (wallpaper, _) = assets.background(state, &state.preferences.background);
            state
                .blurred
                .as_ref()
                .filter(|(source, _)| *source == wallpaper)
                .map(|(_, copy)| copy.clone())
        })
        .flatten();
    let backdrop_dim = if soft_copy.is_some() {
        BACKDROP_SOFT_DIM
    } else {
        BACKDROP_DIM
    };
    if backdrop_mix >= 1.
        && let Some(copy) = &soft_copy
        && state.previous_background.is_none()
    {
        out.image(copy.clone(), screen, 0., false);
        out.shape(screen, 0., c(BACKDROP_COLOR, backdrop_dim));
        return scene_content(out, state, assets, now, pill_x, pill_width);
    }
    let mut layers = |id: &str, alpha: f32| {
        let (base, shade) = assets.background(state, id);
        if alpha >= 1. {
            out.image(base, screen, 0., false);
        } else {
            out.draw.push(Draw::TintedImage(
                base,
                screen,
                0.,
                false,
                [1., 1., 1., alpha],
            ));
        }
        if let Some((shaded, amount)) = shade {
            out.draw.push(Draw::TintedImage(
                shaded,
                screen,
                0.,
                false,
                [1., 1., 1., alpha * amount],
            ));
        }
    };
    if let Some((previous, start)) = &state.previous_background {
        layers(previous, 1.);
        let alpha = (start.elapsed().as_secs_f32() / state.background_fade).min(1.);
        layers(&state.preferences.background, alpha);
    } else {
        layers(&state.preferences.background, 1.);
    }
    if let Some((color, alpha)) = state.wallpaper_tint(now) {
        out.shape(Rect::new(0., 0., 1920., 1080.), 0., c(color, alpha));
    }
    // Unsplash photos credit their photographer, quietly, in the bottom-right corner.
    if state.page == Page::Home
        && let Some(credit) = state
            .wallpapers
            .iter()
            .find(|item| item.id == state.preferences.background)
            .and_then(|item| item.credit.as_ref())
    {
        let line = format!("Photo by {} on Unsplash", credit.name);
        let style = text(15.2, 500, 0.);
        // Centred in a roomier box so a slightly short measurement can't wrap "Unsplash"
        // out of sight; the right edge still lands at 1836.
        let width = assets.width(&line, style).min(700.);
        out.text(
            &line,
            Rect::new(1836. - width - 60., 1036., width + 120., 22.),
            style,
            c(0xffffff, 0.55),
            true,
        );
    }
    weather_effect(&mut out, state, now);
    if backdrop_mix > 0. {
        if let Some(copy) = &soft_copy {
            out.draw.push(Draw::TintedImage(
                copy.clone(),
                screen,
                0.,
                false,
                [1., 1., 1., backdrop_mix],
            ));
        }
        out.shape(screen, 0., c(BACKDROP_COLOR, backdrop_dim * backdrop_mix));
    }
    scene_content(out, state, assets, now, pill_x, pill_width)
}

/// The dark layer over the soft copy, and over the plain wallpaper when dimmed (or while the
/// soft copy of a new wallpaper is still being made).
const BACKDROP_COLOR: u32 = 0x05070c;
const BACKDROP_SOFT_DIM: f32 = 0.24;
const BACKDROP_DIM: f32 = 0.52;

/// Everything over the wallpaper: the page, its notices and the navigation.
fn scene_content(
    mut out: Scene,
    state: &State,
    assets: &Assets,
    now: OffsetDateTime,
    pill_x: f32,
    pill_width: f32,
) -> Scene {
    let content_start = out.draw.len();
    if recents_replaces_page(state) {
        out.shape(
            Rect::new(0., 0., 1920., 1080.),
            0.,
            c(0x080b12, RECENTS_BACKDROP_OPACITY),
        );
        recents_view::render(&mut out, state, assets);
        if let Some((notice, _)) = &state.notice {
            toast(&mut out, state, assets, notice);
        }
        return out;
    }
    let viewport = state.content_viewport();
    let main_bottom = viewport.y + viewport.h;
    if state.page == Page::Home {
        out.draw.push(Draw::Clip(Some(viewport)));
    }
    match state.page {
        Page::Home => home(&mut out, state, assets, now),
        Page::Apps => library(&mut out, state, assets),
        Page::Settings => settings(&mut out, state, assets, now),
    }
    if let Some(error) = &state.error
        && !state.inventory.apps.is_empty()
        && !out
            .controls
            .iter()
            .any(|control| control.target == Target::Retry)
    {
        let rect = Rect::new(84., main_bottom - 66., 1752., 54.);
        out.shape(rect, 11.2, c(0xad7c3e, 0.07));
        out.border(rect, 11.2, 1., c(0xedc596, 0.19));
        out.icon(
            assets,
            "alert",
            Rect::new(104., rect.y + 18., 18., 18.),
            c(0xf3ddbd, 1.),
        );
        out.text(
            error,
            Rect::new(138., rect.y + 16., 1500., 35.),
            text(14.4, 400, 0.),
            c(0xf3ddbd, 1.),
            false,
        );
        let retry = Rect::new(1720., rect.y + 8., 96., 38.);
        out.text(
            state.preferences.language.t("retry"),
            Rect::new(retry.x, retry.y + 10., retry.w, 20.),
            text(14.4, 500, 0.),
            c(0xf3ddbd, 1.),
            true,
        );
        if state.focus == Target::Retry {
            out.border(retry, 6.4, 2., WHITE);
        }
        out.control(Target::Retry, retry, false);
    }
    out.draw.push(Draw::EdgeFade(None));
    out.draw.push(Draw::Clip(None));
    let header_start = out.draw.len();
    header(&mut out, state, assets, now, pill_x, pill_width);
    if state.music_sources_open
        && let Some(anchor) = out
            .controls
            .iter()
            .find(|control| control.target == Target::Music(5))
            .map(|control| control.rect)
    {
        music_sources_dropdown(&mut out, state, assets, anchor);
    }
    // The TV's own keyboard has no text field: an app being renamed shows what is typed (B191).
    if matches!(state.overlay, Some(Overlay::SystemKeyboard))
        && state.keyboard_field == TextField::AppName
    {
        app_rename_field(&mut out, state);
    }
    if let Some(
        overlay @ (Overlay::Options { .. }
        | Overlay::Delete { .. }
        | Overlay::BackgroundOptions { .. }
        | Overlay::BackgroundDelete { .. }
        | Overlay::Keyboard
        | Overlay::Inputs
        | Overlay::Videos
        | Overlay::Quick
        | Overlay::WallpaperUpload
        | Overlay::TileEditor
        | Overlay::AppManager
        | Overlay::Seerr { .. }),
    ) = &state.overlay
    {
        let anchor = match overlay {
            Overlay::BackgroundOptions { id, .. } => out.controls.iter()
                .find(|control| matches!(control.target, Target::Background(index) if state.background_id(index) == Some(id.as_str())))
                .map(|control| Rect::new(control.rect.x, control.rect.y, control.rect.w, 202.5)),
            Overlay::Options { id, .. } => out
                .controls
                .iter()
                .find(|control| control.target == Target::App(id.clone()))
                .map(|control| {
                    // Hit regions include captions, artwork does not. Reusing the
                    // full hit region here stretches the lifted card vertically.
                    let mut rect = control.rect;
                    let names = if state.page == Page::Home {
                        state.preferences.show_home_names
                    } else {
                        state.preferences.show_app_names
                    };
                    if names
                        && let Some(app) = state.inventory.apps.iter().find(|app| &app.id == id)
                    {
                        rect.h -= 18.4 + caption_height(state, assets, app, rect.w);
                    }
                    rect
                }),
            Overlay::Inputs => out
                .controls
                .iter()
                .find(|control| control.target == Target::InputsButton)
                .map(|control| control.rect),
            _ => None,
        };
        out.controls.clear();
        let start = out.draw.len();
        // The quick panel dims less: Home stays visible beside it.
        let dim = if matches!(overlay, Overlay::Quick) {
            0.38
        } else {
            0.70
        };
        out.shape(Rect::new(0., 0., 1920., 1080.), 0., c(0x080b12, dim));
        if matches!(
            overlay,
            Overlay::Options { .. } | Overlay::BackgroundOptions { .. }
        ) && let Some(opened) = state.panel_started
        {
            // The lifted card stays opaque while the backdrop and popup fade.
            // Fading it over its dimmed parent copy causes a brightness dip.
            out.fade(start, (opened.elapsed().as_secs_f32() / 0.12).min(1.), 1.);
        }
        match overlay {
            Overlay::Options { id, .. } | Overlay::BackgroundOptions { id, .. } => {
                options(&mut out, state, assets, id, anchor)
            }
            Overlay::Delete { id, .. } | Overlay::BackgroundDelete { id, .. } => {
                delete_confirmation(&mut out, state, assets, id)
            }
            Overlay::Keyboard => keyboard(&mut out, state, assets),
            Overlay::Inputs => inputs_menu(&mut out, state, assets, anchor),
            Overlay::Videos => videos_menu(&mut out, state, assets),
            Overlay::Quick => quick_panel(&mut out, state, assets),
            Overlay::WallpaperUpload => wallpaper_upload(&mut out, state, assets),
            Overlay::TileEditor => tile_editor(&mut out, state, assets),
            Overlay::AppManager => app_manager(&mut out, state, assets),
            Overlay::Seerr { .. } => seerr_panel(&mut out, state, assets),
            Overlay::SystemKeyboard | Overlay::Recents { .. } => {}
        }
        if !matches!(
            overlay,
            Overlay::Options { .. } | Overlay::BackgroundOptions { .. }
        ) && let Some(opened) = state.panel_started
        {
            out.fade(start, (opened.elapsed().as_secs_f32() / 0.12).min(1.), 1.);
        }
    }
    if state.recents_open() || state.recents.visibility > 0. {
        // Crossfade the actual parent interface as well as the dimmed stage.
        // Retain outgoing visuals after dismissal, while input immediately
        // belongs to the restored parent. No geometry or hit targets move.
        let parent_controls = std::mem::take(&mut out.controls);
        let parent_modal = out.modal;
        out.fade(content_start, 1. - state.recents.visibility, 1.);
        let start = out.draw.len();
        out.shape(
            Rect::new(0., 0., 1920., 1080.),
            0.,
            c(0x080b12, RECENTS_BACKDROP_OPACITY),
        );
        recents_view::render(&mut out, state, assets);
        out.fade(start, state.recents.visibility, 1.);
        // Dim the wallpaper beneath the outgoing interface rather than over it. While both
        // fade, the backdrop and Recents' full-screen gradient then lie directly on the
        // wallpaper, and the renderer folds them into it instead of two more full-screen
        // passes per frame of the crossfade.
        let fills = out.draw[start..]
            .iter()
            .take_while(|draw| full_screen_fill(draw))
            .count();
        let moved: Vec<_> = out.draw.drain(start..start + fills).collect();
        out.draw.splice(content_start..content_start, moved);
        if !state.recents_open() {
            out.controls = parent_controls;
            out.modal = parent_modal;
        }
    }
    if let Some((notice, _)) = &state.notice {
        toast(&mut out, state, assets, notice);
    }
    // A page just entered eases in: the app drawer rises, Home settles down from above it,
    // and Settings fades up.
    if let Some((page, progress)) = state.page_motion_progress()
        && state.ambient.is_none()
        && state.waking.is_none()
    {
        let eased = crate::state::ease(progress);
        out.fade_range(content_start, header_start, eased, 1.);
        let lift = match page {
            Page::Apps => 90.,
            Page::Home => -60.,
            Page::Settings => 24.,
        };
        out.shift_range(content_start, header_start, lift * (1. - eased));
        let end = out.draw.len();
        out.fade_range(header_start, end, eased, 1.);
    }
    if state.ambient.is_some() {
        ambient(&mut out, state, assets, now, content_start);
    } else if let Some(waking) = state.waking {
        wake(
            &mut out,
            state,
            assets,
            now,
            content_start,
            header_start,
            waking,
        );
    }
    out
}

fn header(
    out: &mut Scene,
    state: &State,
    assets: &Assets,
    now: OffsetDateTime,
    _pill_x: f32,
    _pill_width: f32,
) {
    let language = state.preferences.language;
    let clock = language.clock(
        now,
        state.preferences.hour_24,
        state.preferences.show_seconds,
    );
    // No tabs: the plain clock keeps the top-left corner, sized by Clock size.
    let style = assets.fit_text(
        &clock,
        text(state.preferences.clock_size.font_size(), 500, -0.03),
        760.,
    );
    // 6/5 rather than 1.2 keeps Medium's original 28.8 px line exactly.
    let height = style.size * 6. / 5.;
    // The glass clock replaces the header clock on Home.
    if !(state.preferences.glass_clock && state.page == Page::Home) {
        out.text(
            clock,
            Rect::new(84., 76.8 - height / 2., 760., height),
            style,
            WHITE,
            false,
        );
    }
    // The app drawer keeps its top clear: Up from its first row goes back to Home.
    if state.page == Page::Apps {
        return;
    }
    let button_size = 60.;
    let y = 42.5 + (68.6 - button_size) / 2.;
    let ink = |focused: bool| {
        if focused {
            c(0x2c2c2c, 1.)
        } else {
            c(0xeeeeee, 0.73)
        }
    };
    // The gear (Luma settings) at the top right, then LG's settings and Inputs to its left.
    let gear = Rect::new(1836. - button_size, y, button_size, button_size);
    let focused = state.focus == Target::Nav(2) && !state.pointer;
    let hovered = state.pointer && state.hover == Some(Target::Nav(2));
    out.pill(gear, focused || hovered, state.page == Page::Settings);
    out.icon(
        assets,
        "gear",
        Rect::new(
            gear.x + (gear.w - 26.) / 2.,
            gear.y + (gear.h - 26.) / 2.,
            26.,
            26.,
        ),
        ink(focused || hovered),
    );
    out.control(Target::Nav(2), gear, false);
    if state.updates_badge() {
        update_dot(out, (gear.x + gear.w - 18., gear.y + 6.));
    }
    // TV settings and Inputs now live in the quick settings panel behind the gear.
    // Music display Note only: a note beside the gear, dim while paused; choosing it drops the
    // music controls down beneath it.
    if state.music_note_shown() && state.ambient.is_none() {
        let note = Rect::new(gear.x - button_size - 14., y, button_size, button_size);
        let focused = (state.focus == Target::MusicNote || state.music_panel) && !state.pointer;
        let hovered = state.pointer && state.hover == Some(Target::MusicNote);
        out.pill(note, focused || hovered, false);
        let ink = if focused || hovered {
            c(0x2c2c2c, 1.)
        } else if state.music_paused || state.music.is_none() {
            c(0xeeeeee, 0.45)
        } else {
            c(0xffffff, 0.95)
        };
        out.icon(
            assets,
            "music-note",
            Rect::new(note.x + 17., note.y + 17., 26., 26.),
            ink,
        );
        out.control(Target::MusicNote, note, false);
        if state.music_panel {
            music_line(
                out,
                state,
                assets,
                1836. - FORECAST_WIDTH - 22.,
                note.y + note.h + 36.,
                1.,
                true,
            );
        }
    }
}

fn inputs_button(out: &mut Scene, assets: &Assets, language: Language, rect: Rect, lit: bool) {
    out.pill(rect, lit, false);
    let ink = if lit {
        c(0x2c2c2c, 1.)
    } else {
        c(0xeeeeee, 0.73)
    };
    out.icon(
        assets,
        "input-hdmi",
        Rect::new(rect.x + 20., rect.y + (rect.h - 24.) / 2., 24., 24.),
        ink,
    );
    out.text(
        language.t("inputs"),
        Rect::new(
            rect.x + 54.,
            rect.y + (rect.h - 25.) / 2.,
            rect.w - 54.,
            25.,
        ),
        text(20.8, 550, -0.02),
        ink,
        false,
    );
}

/// The Inputs menu under its button: Live TV, then each input with whether a device is plugged
/// in. OK switches to it; Back returns to the button.
/// Light rain or snow over the wallpaper, behind everything else. Each drop's place comes
/// from its index and the time alone, so nothing is stored between frames.
fn weather_effect(out: &mut Scene, state: &State, now: OffsetDateTime) {
    use crate::state::Precipitation;
    let Some(kind) = state.precipitation() else {
        return;
    };
    // Seconds within the hour keep the float precise; drops simply wrap every hour. While Home
    // is idle the drops rest: their clock holds still, stepping once a minute (B198).
    let t = if state.preferences.reduced_motion {
        0.
    } else {
        state.precipitation_seconds(
            now.unix_timestamp().rem_euclid(3600) as f32 + now.nanosecond() as f32 / 1e9,
        )
    };
    let hash = |n: u32| -> f32 {
        let mut x = n.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
        x ^= x >> 15;
        x = x.wrapping_mul(0x2C1B_3C6D);
        x ^= x >> 12;
        (x % 10_000) as f32 / 10_000.
    };
    match kind {
        Precipitation::Rain => {
            for i in 0..140u32 {
                let speed = 900. + hash(i * 3) * 500.;
                let length = 22. + hash(i * 5) * 18.;
                let y = (hash(i * 7) * 1180. + t * speed).rem_euclid(1180.) - 100.;
                let x = (hash(i * 11) * 1980. - t * 60.).rem_euclid(1980.) - 30.;
                out.shape(
                    Rect::new(x, y, 1.6, length),
                    0.8,
                    c(0xd8e4f2, 0.10 + hash(i * 13) * 0.12),
                );
            }
        }
        Precipitation::Snow => {
            for i in 0..110u32 {
                let speed = 28. + hash(i * 3) * 46.;
                let size = 2.5 + hash(i * 5) * 4.;
                let y = (hash(i * 7) * 1140. + t * speed).rem_euclid(1140.) - 30.;
                let sway = (t * (0.4 + hash(i * 17) * 0.5) + hash(i * 19) * 6.3).sin() * 18.;
                let x = (hash(i * 11) * 1920. + sway).rem_euclid(1920.);
                out.shape(
                    Rect::new(x, y, size, size),
                    size / 2.,
                    c(0xffffff, 0.35 + hash(i * 13) * 0.35),
                );
            }
        }
    }
}

/// The quick settings panel: a frosted sheet sliding in from the right, two buttons a row,
/// with "All settings" at the bottom.
fn quick_panel(out: &mut Scene, state: &State, assets: &Assets) {
    let language = state.preferences.language;
    let start = out.draw.len();
    // Sized to its buttons, with "All settings" below them.
    let (pad, gap, tile_h) = (44., 20., 172.);
    let keys = state.quick_keys();
    let rows = keys.len().div_ceil(2) as f32;
    let panel = Rect::new(
        1240.,
        40.,
        640.,
        112. + rows * (tile_h + gap) + 8. + 84. + 44.,
    );
    out.modal = Some(panel);
    out.shadow(panel, 36., 120., 25., 0.45);
    out.draw.push(Draw::RoundedGradient(
        panel,
        36.,
        c(0x34383b, 0.93),
        c(0x24282d, 0.97),
    ));
    out.border(panel, 36., 1., c(0xffffff, 0.14));
    out.text(
        language.t("quickSettings"),
        Rect::new(panel.x + 44., panel.y + 40., panel.w - 88., 40.),
        text(30., 600, -0.01),
        WHITE,
        false,
    );
    let tile_w = (panel.w - pad * 2. - gap) / 2.;
    let lit = |target: &Target| {
        (state.focus == *target && !state.pointer)
            || (state.pointer && state.hover.as_ref() == Some(target))
    };
    for (index, key) in keys.iter().enumerate() {
        let rect = Rect::new(
            panel.x + pad + (index % 2) as f32 * (tile_w + gap),
            panel.y + 112. + (index / 2) as f32 * (tile_h + gap),
            tile_w,
            tile_h,
        );
        let target = Target::Quick(*key);
        let focused = lit(&target);
        if focused {
            out.draw.push(Draw::RoundedGradient(
                rect,
                26.,
                c(0xfafafa, 1.),
                c(0xe5e5e5, 1.),
            ));
        } else {
            out.shape(rect, 26., c(0xffffff, 0.09));
            out.border(rect, 26., 1., c(0xffffff, 0.08));
        }
        let ink = if focused { c(0x242424, 1.) } else { WHITE };
        out.icon(
            assets,
            key.icon(),
            Rect::new(rect.x + 26., rect.y + 26., 36., 36.),
            ink,
        );
        out.text(
            language.t(key.label_key()),
            Rect::new(rect.x + 26., rect.y + 86., rect.w - 52., 30.),
            text(22., 600, 0.),
            ink,
            false,
        );
        out.control(target, rect, false);
    }
    let all = Rect::new(
        panel.x + pad,
        panel.y + 112. + rows * (tile_h + gap) + 8.,
        panel.w - pad * 2.,
        84.,
    );
    let focused = lit(&Target::QuickAll);
    if focused {
        out.draw.push(Draw::RoundedGradient(
            all,
            22.,
            c(0xfafafa, 1.),
            c(0xe5e5e5, 1.),
        ));
    } else {
        out.shape(all, 22., c(0xffffff, 0.09));
    }
    let ink = if focused { c(0x242424, 1.) } else { WHITE };
    out.icon(
        assets,
        "gear",
        Rect::new(all.x + 26., all.y + 27., 30., 30.),
        ink,
    );
    out.text(
        language.t("allSettings"),
        Rect::new(all.x + 72., all.y + 26., all.w - 140., 32.),
        text(23., 600, 0.),
        ink,
        false,
    );
    out.icon(
        assets,
        "right",
        Rect::new(all.x + all.w - 52., all.y + 30., 24., 24.),
        ink,
    );
    out.control(Target::QuickAll, all, false);
    // It slides in from the right edge as it opens.
    if let Some(opened) = state.panel_started {
        let progress = crate::state::ease((opened.elapsed().as_secs_f32() / 0.32).min(1.));
        let end = out.draw.len();
        out.shift_range_x(start, end, 120. * (1. - progress));
    }
}

fn inputs_menu(out: &mut Scene, state: &State, assets: &Assets, button: Option<Rect>) {
    let language = state.preferences.language;
    let choices = state.input_choices();
    let button = button.unwrap_or(Rect::new(1600., 47.2, 160., 60.));
    // The button stays lit above the dimmed screen while its menu is open.
    inputs_button(out, assets, language, button, true);
    let (width, row_h, pad) = (520., 84., 16.);
    let panel = Rect::new(
        (button.x + button.w - width).max(84.),
        button.y + button.h + 16.,
        width,
        pad * 2. + row_h * choices.len() as f32 - 8.,
    );
    out.modal = Some(panel);
    out.shadow(panel, 27.2, 120., 25., 0.47);
    out.draw.push(Draw::RoundedGradient(
        panel,
        27.2,
        c(0x34383b, 0.96),
        c(0x24282d, 0.988),
    ));
    out.border(panel, 27.2, 1., c(0xffffff, 0.12));
    for (index, id) in choices.iter().enumerate() {
        let rect = Rect::new(
            panel.x + pad,
            panel.y + pad + index as f32 * row_h,
            panel.w - pad * 2.,
            row_h - 8.,
        );
        let target = Target::InputPick(id.clone());
        let focused = state.focus == target;
        out.shape(rect, 12., c(0xffffff, if focused { 0.96 } else { 0.10 }));
        let ink = if focused { c(0x242424, 1.) } else { WHITE };
        let input = state.inventory.inputs.iter().find(|input| &input.id == id);
        let (icon, title, detail) = match input {
            Some(input) => (
                format!("input-{}", state.preferences.input_icon_shown(input)),
                state.preferences.input_title(input).to_owned(),
                Some(input_status(
                    input,
                    state.preferences.input_title(input),
                    language,
                )),
            ),
            None => (
                "tv".into(),
                state
                    .inventory
                    .apps
                    .iter()
                    .find(|app| &app.id == id)
                    .map_or_else(
                        || id.clone(),
                        |app| state.preferences.app_title(app).to_owned(),
                    ),
                None,
            ),
        };
        out.icon(
            assets,
            &icon,
            Rect::new(rect.x + 20., rect.y + (rect.h - 28.) / 2., 28., 28.),
            ink,
        );
        let title_y = if detail.is_some() {
            rect.y + 12.
        } else {
            rect.y + (rect.h - 26.) / 2.
        };
        out.text(
            &title,
            Rect::new(rect.x + 64., title_y, rect.w - 84., 26.),
            text(20.8, 600, -0.02),
            ink,
            false,
        );
        if let Some(detail) = detail {
            let dot = input.map_or(0., |input| {
                out.shape(
                    Rect::new(rect.x + 64., rect.y + 49., 8., 8.),
                    4.,
                    c(input_status_color(input), 1.),
                );
                14.
            });
            out.text(
                &detail,
                Rect::new(rect.x + 64. + dot, rect.y + 42., rect.w - 84. - dot, 22.),
                text(15.2, 400, 0.),
                if focused {
                    c(0x242424, 0.62)
                } else {
                    c(0xe8e8e8, 0.56)
                },
                false,
            );
        }
        out.control(target, rect, false);
    }
}

/// The Screensaver videos list, where the quick panel was: each video's title and length.
fn videos_menu(out: &mut Scene, state: &State, assets: &Assets) {
    let language = state.preferences.language;
    let videos = &state.screensavers.videos;
    let (row_h, pad) = (84., 16.);
    let panel = Rect::new(
        1240.,
        40.,
        640.,
        112. + row_h * videos.len() as f32 - 8. + pad + 28.,
    );
    out.modal = Some(panel);
    out.shadow(panel, 36., 120., 25., 0.45);
    out.draw.push(Draw::RoundedGradient(
        panel,
        36.,
        c(0x34383b, 0.93),
        c(0x24282d, 0.97),
    ));
    out.border(panel, 36., 1., c(0xffffff, 0.14));
    out.text(
        language.t("screensaverVideos"),
        Rect::new(panel.x + 44., panel.y + 40., panel.w - 88., 40.),
        text(30., 600, -0.01),
        WHITE,
        false,
    );
    for (index, video) in videos.iter().enumerate() {
        let rect = Rect::new(
            panel.x + 28.,
            panel.y + 112. + index as f32 * row_h,
            panel.w - 56.,
            row_h - 8.,
        );
        let target = Target::VideoPick(index);
        let focused = (state.focus == target && !state.pointer)
            || (state.pointer && state.hover.as_ref() == Some(&target));
        out.shape(rect, 12., c(0xffffff, if focused { 0.96 } else { 0.10 }));
        let ink = if focused { c(0x242424, 1.) } else { WHITE };
        out.icon(
            assets,
            "music-play",
            Rect::new(rect.x + 20., rect.y + (rect.h - 28.) / 2., 28., 28.),
            ink,
        );
        let minutes = (video.minutes > 0)
            .then(|| language.format("minutesShort", &[("minutes", &video.minutes.to_string())]));
        out.text(
            &video.title,
            Rect::new(
                rect.x + 64.,
                if minutes.is_some() {
                    rect.y + 12.
                } else {
                    rect.y + (rect.h - 26.) / 2.
                },
                rect.w - 84.,
                26.,
            ),
            text(20.8, 600, -0.02),
            ink,
            false,
        );
        if let Some(minutes) = minutes {
            out.text(
                &minutes,
                Rect::new(rect.x + 64., rect.y + 42., rect.w - 84., 22.),
                text(15.2, 400, 0.),
                if focused {
                    c(0x242424, 0.62)
                } else {
                    c(0xe8e8e8, 0.56)
                },
                false,
            );
        }
        out.control(target, rect, false);
    }
}

fn tile(
    out: &mut Scene,
    state: &State,
    assets: &Assets,
    app: &App,
    rect: Rect,
    names: bool,
    pinned: bool,
) {
    let caption_height = if names {
        caption_height(state, assets, app, rect.w)
    } else {
        0.
    };
    let label_height = if names { 18.4 + caption_height } else { 0. };
    out.control(
        Target::App(app.id.clone()),
        Rect::new(rect.x, rect.y, rect.w, rect.h + label_height),
        true,
    );
    let viewport = if state.page == Page::Home {
        state.favorites_viewport()
    } else {
        state.content_viewport()
    };
    let top = if state.page == Page::Apps {
        0.
    } else {
        MAIN_TOP
    };
    if rect.y + rect.h + label_height < top
        || rect.y > 1054.
        || rect.x + rect.w + 40. < viewport.x
        || rect.x - 40. > viewport.x + viewport.w
    {
        return;
    }
    let start = out.draw.len();
    let focused = state.focus == Target::App(app.id.clone());
    // App transparency: on Home every tile but the selected one is also drawn in shades of
    // gray, so the row looks alike and the selected app is the one in colour (1.31.2).
    let transparency = state.preferences.tile_transparency();
    let gray = state.page == Page::Home
        && !focused
        && state.moving.is_none()
        && transparency != crate::model::TileTransparency::Off;
    if gray {
        out.draw.push(Draw::Gray(true));
    }
    // The selected tile grows 7% and rises 8 px; its hit area stays put for the pointer.
    let lift = state.tile_lift(&Target::App(app.id.clone()));
    let rect = if lift > 0. {
        let grow = 1. + 0.07 * lift;
        let (w, h) = (rect.w * grow, rect.h * grow);
        Rect::new(
            rect.x - (w - rect.w) / 2.,
            rect.y - (h - rect.h) / 2. - 8. * lift,
            w,
            h,
        )
    } else {
        rect
    };
    let depth = if focused { lift.max(0.5) } else { lift };
    out.shadow(
        rect,
        19.2,
        22. + 22. * depth,
        9. + 12. * depth,
        0.165 + 0.36 * depth,
    );
    let favorite_color = app_face(
        out,
        assets,
        app,
        state.preferences.app_title(app),
        rect,
        state.preferences.language,
        19.2,
    );
    // Tone down bright tiles: a light card is darkened to sit with the row, and shows its true
    // colours as it is selected (with the lift, or at once without it).
    let mut tone_layer = None;
    if state.preferences.tone_down_tiles
        && let Some(darken) = tone_down(assets, app)
    {
        let shown = if state.preferences.tile_lift && !state.preferences.reduced_motion {
            lift
        } else if focused {
            1.
        } else {
            0.
        };
        let alpha = darken * (1. - shown);
        if alpha > 0.002 {
            tone_layer = Some((out.draw.len(), alpha));
            out.shape(rect, 19.2, c(0x000000, alpha));
        }
    }
    if pinned {
        favorite_badge(out, assets, rect, favorite_color);
    }
    if state.moving.as_ref() == Some(&app.id) {
        let indicator = Rect::new(
            rect.x + rect.w / 2. - 37.6,
            rect.y + rect.h - 33.6,
            75.2,
            24.,
        );
        out.shape(indicator, 16., c(0x101318, 0.79));
        // Both arrows sit the same distance from their edge of the badge (upstream #367).
        let arrow_size = 16.;
        let arrow_padding = 14.;
        let arrow_y = indicator.y + (indicator.h - arrow_size) / 2.;
        out.icon(
            assets,
            "left",
            Rect::new(indicator.x + arrow_padding, arrow_y, arrow_size, arrow_size),
            c(0xededed, 1.),
        );
        out.icon(
            assets,
            "arrow",
            Rect::new(
                indicator.x + indicator.w - arrow_padding - arrow_size,
                arrow_y,
                arrow_size,
                arrow_size,
            ),
            c(0xededed, 1.),
        );
    }
    if focused {
        out.tile_ring(rect, 19.2);
    }
    if state.page == Page::Apps && state.filter == 5 {
        out.fade(start, 0.45, 1.);
    }
    if state.pressed.as_ref() == Some(&Target::App(app.id.clone())) {
        out.fade(start, 1., 0.85);
    }
    if names {
        out.text(
            format!(
                "{}{}",
                state.preferences.app_title(app),
                if state.filter == 5 {
                    format!(" · {}", state.preferences.language.t("hiddenLabel"))
                } else {
                    String::new()
                }
            ),
            Rect::new(
                rect.x + 4.,
                rect.y + rect.h + 18.4,
                rect.w - 8.,
                caption_height,
            ),
            text(20.8, if focused { 600 } else { 550 }, -0.02).leading(1.4),
            if focused {
                c(0xffffff, 1.)
            } else {
                c(0xececec, 0.66)
            },
            true,
        );
    }
    // Moving a tile, or on Home with App transparency: every tile but the selected one is
    // translucent, all of them while the focus is elsewhere on Home.
    if state.moving.is_some() && state.moving.as_ref() != Some(&app.id) {
        out.fade(start, 0.48, 1.);
    } else if state.page == Page::Home
        && !focused
        && transparency != crate::model::TileTransparency::Off
    {
        out.fade(start, transparency.alpha(), 1.);
    }
    // The darkening keeps its strength through the fades above: over a see-through tile it
    // darkens the wallpaper showing through as well, so a light wallpaper can't keep the tile
    // light (1.31.1).
    if let Some((index, alpha)) = tone_layer
        && let Some(Draw::Shape(_, _, _, color)) = out.draw.get_mut(index)
    {
        color[3] = alpha;
    }
    if gray {
        out.draw.push(Draw::Gray(false));
    }
}

fn favorite_badge(out: &mut Scene, assets: &Assets, card: Rect, color: Color) {
    let icon = Rect::new(card.x + card.w - 27.2, card.y + 11.2, 16., 16.);
    out.icon(assets, "heart-filled", icon, color);
}

/// Shared card artwork for Home, Apps and Recents. Curated vectors always take
/// precedence over installed artwork, with the same relative logo proportions.
/// `title`: the name Lume shows for the app (a custom one, B191), drawn on faces without a logo.
/// The black layer's opacity that tones down this app's card, if it is a light one: only
/// installed icons have light cards (Lume's own cards all stay under the cap; Prime Video's
/// blue, the lightest, is about 0.42).
fn tone_down(assets: &Assets, app: &App) -> Option<f32> {
    if crate::branding::for_key(&app.brand).is_some() {
        return None;
    }
    let artwork = assets.artwork.get(app.icon.as_ref()?)?;
    let darken = artwork.tone_down();
    (darken > 0.).then_some(darken)
}

fn app_face(
    out: &mut Scene,
    assets: &Assets,
    app: &App,
    title: &str,
    rect: Rect,
    language: Language,
    radius: f32,
) -> Color {
    let logo = crate::branding::for_key(&app.brand);
    let artwork = logo
        .is_none()
        .then(|| {
            app.icon
                .as_ref()
                .and_then(|source| assets.artwork.get(source))
        })
        .flatten();
    // The heart's centre is 19.2px below the top, outside the inset installed icon.
    // Bundled and generic surfaces are dark, so their badge remains white.
    let favorite_color = if artwork
        .as_ref()
        .is_some_and(|image| image.dark_badge(19.2 / rect.h))
    {
        c(0x000000, 1.)
    } else {
        c(0xffffff, 1.)
    };
    let installed = artwork.is_some();
    if let Some(image) = artwork {
        out.draw.push(Draw::AppImage(image, rect, radius, [1.; 4]));
    } else {
        out.image(
            assets.path(format!("surfaces/{}.png", app.brand)),
            rect,
            radius,
            false,
        );
    }
    out.border(rect, radius, 1., c(0xffffff, 0.063));
    if let Some(brand) = logo {
        let (ratio, height) = brand.artwork_size();
        let height = height * rect.h / FACE_HEIGHT;
        out.image(
            assets.path(format!("logos/{}.lvec", app.brand)),
            Rect::new(
                rect.x + rect.w * (1. - ratio) / 2.,
                rect.y + (rect.h - height) / 2.,
                rect.w * ratio,
                height,
            ),
            0.,
            true,
        );
    } else if !installed {
        brand_mark(out, assets, app, title, rect, language);
    }
    favorite_color
}

fn caption_height(state: &State, assets: &Assets, app: &App, width: f32) -> f32 {
    let title = format!(
        "{}{}",
        state.preferences.app_title(app),
        if state.filter == 5 {
            format!(" · {}", state.preferences.language.t("hiddenLabel"))
        } else {
            String::new()
        }
    );
    let style = text(
        20.8,
        if state.focus == Target::App(app.id.clone()) {
            600
        } else {
            550
        },
        -0.02,
    )
    .leading(1.4);
    (assets.lines(&title, style, width - 8.) as f32 * style.size * style.line_height).max(58.24)
}

fn brand_mark(
    out: &mut Scene,
    assets: &Assets,
    app: &App,
    title: &str,
    rect: Rect,
    language: Language,
) {
    let scale = rect.h / FACE_HEIGHT;
    let rect = Rect::new(
        rect.x / scale,
        rect.y / scale,
        rect.w / scale,
        rect.h / scale,
    );
    let start = out.draw.len();
    let (cx, cy) = rect.center();
    match app.brand.as_str() {
        "plex" => {
            out.text(
                "ple",
                Rect::new(cx - 63., cy - 35.2, 130., 70.4),
                text(70.4, 650, -0.08).leading(1.),
                WHITE,
                false,
            );
            out.text(
                "x",
                Rect::new(cx + 20., cy - 35.2, 60., 70.4),
                text(70.4, 800, -0.08).leading(1.),
                c(0xe6aa25, 1.),
                false,
            );
        }
        "spotify" => {
            out.icon(
                assets,
                "spotify",
                Rect::new(cx - 77., cy - 20., 40., 40.),
                c(0x5ae08c, 1.),
            );
            out.text(
                "Spotify",
                Rect::new(cx - 29., cy - 14.4, 120., 36.),
                text(28.8, 650, -0.04).leading(1.),
                c(0x5ae08c, 1.),
                false,
            );
        }
        "kodi" => {
            out.icon(
                assets,
                "kodi",
                Rect::new(cx - 76., cy - 22.5, 45., 45.),
                WHITE,
            );
            out.text(
                "kodi",
                Rect::new(cx - 18., cy - 24.8, 130., 60.),
                text(49.6, 350, -0.04).leading(1.),
                WHITE,
                false,
            );
        }
        brand => {
            let (icon, label) = match brand {
                "live-tv" => ("tv", language.t("liveTV")),
                "homebrew" => ("coffee", language.t("homebrew")),
                "browser" => ("globe", language.t("browser")),
                "moonlight" => ("moonlight", "Moonlight"),
                "gaming" => ("gaming", title),
                "custom" => (app.mark, title),
                _ => ("generic", title),
            };
            let font = if brand == "generic" {
                text(18.4, 500, -0.035).leading(1.35)
            } else {
                text(24., 500, -0.035).leading(1.2)
            };
            let w = (assets.width(label, font) + 54.4).min(rect.w - 32.);
            let label_w = rect.w - 54.4 - 32.;
            let label_h =
                (assets.lines(label, font, label_w) as f32 * font.size * font.line_height)
                    .min(rect.h - 32.);
            out.icon(
                assets,
                icon,
                Rect::new(cx - w / 2., cy - 20.8, 41.6, 41.6),
                WHITE,
            );
            out.text(
                label,
                Rect::new(cx - w / 2. + 54.4, cy - label_h / 2., label_w, label_h),
                font,
                WHITE,
                false,
            );
        }
    }
    if scale != 1. {
        for draw in &mut out.draw[start..] {
            let rect = match draw {
                Draw::Text(_, rect, style, _, _) => {
                    style.size *= scale;
                    rect
                }
                Draw::TintedImage(_, rect, _, _, _) => rect,
                _ => continue,
            };
            *rect = Rect::new(
                rect.x * scale,
                rect.y * scale,
                rect.w * scale,
                rect.h * scale,
            );
        }
    }
}

fn home(out: &mut Scene, state: &State, assets: &Assets, now: OffsetDateTime) {
    if state.preferences.glass_clock {
        // While the ambient screen shows or wakes, it draws the clock block itself.
        if state.ambient.is_none() && (state.waking.is_none() || state.preferences.reduced_motion) {
            // No tabs above it any more: the clock's soft halo may fade out all the way to the
            // top edge instead of being cut off where the old tab bar ended.
            let viewport = state.content_viewport();
            out.draw.push(Draw::Clip(Some(Rect::new(
                0.,
                0.,
                1920.,
                viewport.y + viewport.h,
            ))));
            glass_clock(out, state, assets, now, None, 0., 1.);
            out.draw.push(Draw::Clip(Some(viewport)));
        }
    } else {
        home_heading(out, state, assets, now);
    }
    home_content(out, state, assets);
}

/// The next five days, when the forecast is switched on and the service sent them.
fn forecast_days(state: &State) -> Option<[weather::Day; 5]> {
    if !state.preferences.show_weather || !state.preferences.show_forecast {
        return None;
    }
    let place = state.preferences.weather_location.as_ref()?;
    state.weather.reading(place)?.daily
}

const FORECAST_COLUMN: f32 = 96.;
const FORECAST_GAP: f32 = 22.;
const FORECAST_HEIGHT: f32 = 100.;
const FORECAST_WIDTH: f32 = 5. * FORECAST_COLUMN + 4. * FORECAST_GAP;

/// Five compact columns: day, condition icon, high and low.
fn forecast_row(
    out: &mut Scene,
    state: &State,
    assets: &Assets,
    days: [weather::Day; 5],
    x: f32,
    y: f32,
    opacity: f32,
) {
    let language = state.preferences.language;
    let names: Vec<&str> = language.t("weekdaysShort").split(',').collect();
    let unit = state.preferences.temperature_unit;
    let degrees = |celsius: f64| {
        weather::format_temperature(celsius, unit)
            .trim_end_matches(['C', 'F'])
            .to_owned()
    };
    let halo = opacity.min(1.);
    // A dark translucent panel, like the top bar's, and a faint shadow under each label
    // keep the small text readable over bright, busy wallpapers.
    out.shape(
        Rect::new(
            x - 22.,
            y - 14.,
            FORECAST_WIDTH + 44.,
            FORECAST_HEIGHT + 22.,
        ),
        30.,
        c(0x14171d, 0.42 * halo),
    );
    let shaded = |out: &mut Scene, value: &str, rect: Rect, style: TextStyle, color: Color| {
        for (dx, dy, alpha) in [(0., 2., 0.45), (1., 1., 0.3), (-1., 1., 0.3)] {
            out.text(
                value.to_owned(),
                Rect::new(rect.x + dx, rect.y + dy, rect.w, rect.h),
                style,
                c(0x000000, alpha * halo),
                false,
            );
        }
        out.text(value.to_owned(), rect, style, color, false);
    };
    for (index, day) in days.into_iter().enumerate() {
        let left = x + index as f32 * (FORECAST_COLUMN + FORECAST_GAP);
        let centre = left + FORECAST_COLUMN / 2.;
        let name = names.get(day.weekday as usize).copied().unwrap_or("");
        let label = text(18.4, 600, 0.02);
        let width = assets.width(name, label) + 1.;
        shaded(
            out,
            name,
            Rect::new(centre - width / 2., y, width, 24.),
            label,
            c(0xf5f5f5, (0.88 * opacity).min(1.)),
        );
        let condition = weather::day_condition(day);
        out.icon(
            assets,
            &format!("weather-{}", condition.icon),
            Rect::new(centre - 18., y + 31., 36., 36.),
            c(0xf0f0f0, 0.92 * opacity),
        );
        let high = degrees(day.high);
        let low = degrees(day.low);
        let high_style = text(19.2, 600, 0.);
        let low_style = text(19.2, 450, 0.);
        let high_width = assets.width(&high, high_style) + 1.;
        let low_width = assets.width(&low, low_style) + 1.;
        let start = centre - (high_width + 8. + low_width) / 2.;
        shaded(
            out,
            &high,
            Rect::new(start, y + 74., high_width, 26.),
            high_style,
            c(0xf5f5f5, (0.98 * opacity).min(1.)),
        );
        shaded(
            out,
            &low,
            Rect::new(start + high_width + 8., y + 74., low_width, 26.),
            low_style,
            c(0xf5f5f5, (0.72 * opacity).min(1.)),
        );
    }
}

/// The glass clock: date above a large frosted time, and the forecast under it when on.
/// It fits between the header and the favourites, shrinking as the favourites rise.
fn glass_clock(
    out: &mut Scene,
    state: &State,
    assets: &Assets,
    now: OffsetDateTime,
    stops: Option<(AmbientSpot, AmbientSpot, f32)>,
    homeward: f32,
    opacity: f32,
) {
    let language = state.preferences.language;
    let clock = language.clock(now, state.preferences.hour_24, false);
    // "3:41 PM" → "3:41": the period would crowd the glass digits.
    let clock = clock
        .split_whitespace()
        .find(|part| part.contains(':'))
        .unwrap_or(&clock)
        .to_owned();
    let days = forecast_days(state);
    let favourites = 478.5 - state.scroll + state.landing() * LANDING_DROP;
    let (top, bottom) = (128., favourites - 34.);
    let date_height = if state.preferences.show_date { 44. } else { 0. };
    let forecast_height = if days.is_some() {
        FORECAST_HEIGHT + 22.
    } else {
        0.
    };
    // The now-playing line sits under the weather, as part of the block.
    let music_height = if state.music_line_shown() {
        MUSIC_HEIGHT + 30.
    } else {
        0.
    };
    let forecast_height = forecast_height + music_height;
    let room = (bottom - top - date_height - forecast_height).max(80.);
    // The digits' line box is about 1.02 × the size; cap at 330 px. Clock size scales that,
    // and without tabs a larger clock may rise toward the top edge, never into the favourites.
    let scale = match state.preferences.clock_size {
        crate::model::ClockSize::Small => 0.72,
        crate::model::ClockSize::Medium => 1.,
        crate::model::ClockSize::Large => 1.16,
        crate::model::ClockSize::ExtraLarge => 1.32,
    };
    const CEILING: f32 = 56.;
    let largest = ((bottom - CEILING - date_height - forecast_height) / 1.02).max(80.);
    let size = ((room / 1.02).clamp(96., 330.) * scale).min(largest);
    let face = state.preferences.clock_style;
    let style = match face {
        ClockStyle::Thin => text(size, 200, -0.03),
        ClockStyle::Bold => text(size, 800, -0.04),
        ClockStyle::Stacked => text(size * 0.5, 350, -0.03),
        _ => text(size, 600, -0.045),
    }
    .leading(1.0);
    // Stacked shows hours over minutes; every other digital look is one line.
    let (hours, minutes) = clock.split_once(':').unwrap_or((clock.as_str(), ""));
    let widest = if face == ClockStyle::Stacked {
        if hours.len() >= minutes.len() {
            hours
        } else {
            minutes
        }
    } else {
        clock.as_str()
    };
    let fitted = assets.fit_text(&steady(widest), style, 1500.);
    // A dial is as tall as the digits would be; two stacked lines fill the same height.
    let clock_height = if face == ClockStyle::Stacked {
        fitted.size * 2.04
    } else if face.analog() {
        size * 1.02
    } else {
        fitted.size * 1.02
    };
    let face_width = if face.analog() {
        clock_height
    } else {
        tabular_width(assets, widest, fitted)
    };
    let block = date_height + clock_height + forecast_height;
    let centred = top + (bottom - top - block) / 2.;
    // Upper left: the block sits in the corner, its lines left-aligned, on Home and Ambient.
    let corner = state.preferences.clock_position == crate::model::ClockPosition::UpperLeft;
    let home_y = (centred
        + match state.preferences.clock_position {
            crate::model::ClockPosition::Higher => -72.,
            crate::model::ClockPosition::Default => 0.,
            crate::model::ClockPosition::Lower => 52.,
            crate::model::ClockPosition::UpperLeft => top - centred,
        })
    .clamp(CEILING, (bottom - block).max(CEILING));
    // The block's width: the widest of date, time and forecast.
    let date_width = if state.preferences.show_date {
        assets.width(
            &state.preferences.date_format.format(language, now),
            text(20.8, 600, 0.14),
        )
    } else {
        0.
    };
    let block_width =
        face_width
            .max(date_width)
            .max(if days.is_some() { FORECAST_WIDTH } else { 0. });
    const PAD_X: f32 = 120.;
    let block_left = if corner {
        PAD_X
    } else {
        960. - block_width / 2.
    };
    // Each stop as an offset from Home's position, with comfortable padding in the corners.
    let offset = |spot: AmbientSpot| {
        const PAD_Y: f32 = 96.;
        let left = PAD_X - block_left;
        let right = 1920. - PAD_X - block_width - block_left;
        let up = PAD_Y - home_y;
        let down = 1080. - PAD_Y - block - home_y;
        match spot {
            AmbientSpot::Home => (0., 0.),
            AmbientSpot::Center => (0., 540. - block / 2. - home_y),
            AmbientSpot::LowerLeft => (left, down),
            AmbientSpot::UpperLeft => (left, up),
            AmbientSpot::UpperRight => (right, up),
            AmbientSpot::LowerRight => (right, down),
        }
    };
    let (dx, dy) = stops.map_or((0., 0.), |(from, to, glide)| {
        let (a, b) = (offset(from), offset(to));
        // Waking glides the block from wherever it was back to Home.
        let away = 1. - homeward;
        (
            (a.0 + (b.0 - a.0) * glide) * away,
            (a.1 + (b.1 - a.1) * glide) * away,
        )
    });
    // OLED pixel shift: on Home (not Ambient, which moves the block anyway) the block steps
    // through eight spots a few pixels apart, one every three minutes. Ambient in the corner
    // always steps, three times as far.
    let drift = if stops.is_some() && corner {
        3. * (1. - homeward)
    } else if stops.is_none() && state.preferences.pixel_shift {
        1.
    } else {
        0.
    };
    let (dx, dy) = if drift > 0. {
        const SPOTS: [(f32, f32); 8] = [
            (0., 0.),
            (4., -3.),
            (-3., 4.),
            (5., 2.),
            (-4., -4.),
            (2., 5.),
            (-5., 1.),
            (1., -5.),
        ];
        let (x, y) = SPOTS[(now.unix_timestamp() / 180).rem_euclid(8) as usize];
        (dx + x * drift, dy + y * drift)
    } else {
        (dx, dy)
    };
    let mut y = home_y + dy;
    // Where a line of width `width` starts: centred in the block, or at its left edge.
    let anchor = block_left + dx;
    let place = |width: f32| {
        if corner {
            anchor
        } else {
            anchor + (block_width - width) / 2.
        }
    };
    // A soft dark halo behind the date and time keeps them readable on bright wallpapers;
    // on dark ones it disappears into the picture.
    let halo = opacity.min(1.);
    out.shadow(
        Rect::new(
            anchor + 40.,
            y + 36.,
            block_width - 80.,
            date_height + clock_height - 56.,
        ),
        160.,
        170.,
        0.,
        0.36 * halo,
    );
    if state.preferences.show_date {
        let date = state.preferences.date_format.format(language, now);
        let date_style = text(20.8, 600, 0.14);
        let width = assets.width(&date, date_style) + 1.;
        out.text(
            date,
            Rect::new(place(width), y, width, 28.),
            date_style,
            c(0xf5f5f5, (0.82 * opacity).min(1.)),
            false,
        );
        y += date_height;
    }
    match face {
        // Every digit takes the same width, so the time doesn't shift as it changes.
        ClockStyle::Glass => {
            let width = tabular_width(assets, &clock, fitted);
            for (part, rect) in tabular(assets, &clock, fitted, place(width), y, clock_height) {
                glass_text(out, &part, rect, fitted, opacity);
            }
        }
        ClockStyle::Thin | ClockStyle::Bold => {
            let width = tabular_width(assets, &clock, fitted);
            for (part, rect) in tabular(assets, &clock, fitted, place(width), y, clock_height) {
                solid_text(out, &part, rect, fitted, 0.9 * opacity);
            }
        }
        ClockStyle::Stacked => {
            let line = fitted.size * 1.02;
            for (index, (part, alpha)) in [(hours, 0.92), (minutes, 0.6)].into_iter().enumerate() {
                let width = tabular_width(assets, part, fitted);
                let top = y + index as f32 * line;
                for (glyph, rect) in tabular(assets, part, fitted, place(width), top, line) {
                    solid_text(out, &glyph, rect, fitted, alpha * opacity);
                }
            }
        }
        _ => analog_face(
            out,
            face,
            now,
            (
                place(clock_height) + clock_height / 2.,
                y + clock_height / 2.,
            ),
            clock_height / 2.,
            opacity,
        ),
    }
    y += clock_height;
    let mut below = y + 22.;
    if let Some(days) = days {
        forecast_row(
            out,
            state,
            assets,
            days,
            place(FORECAST_WIDTH),
            y + 22.,
            opacity,
        );
        below += FORECAST_HEIGHT + 22.;
    }
    if music_height > 0. {
        // Ambient shows it dimmer, and only Home's can be chosen.
        let ambient = stops.is_some();
        music_line(
            out,
            state,
            assets,
            place(FORECAST_WIDTH),
            below + 8.,
            if ambient { opacity * 0.7 } else { opacity },
            !ambient,
        );
    }
}

/// The music source dropdown under its button: the library, the playlists and the stations,
/// a few rows at a time around the one chosen, the source playing ticked.
fn music_sources_dropdown(out: &mut Scene, state: &State, assets: &Assets, anchor: Rect) {
    const ROW: f32 = 60.;
    const SHOWN: usize = 6;
    const WIDTH: f32 = 560.;
    let sources = state.music_sources();
    let focused = match state.focus {
        Target::MusicSourceItem(index) => index.min(sources.len().saturating_sub(1)),
        _ => 0,
    };
    let shown = sources.len().min(SHOWN);
    let first = focused
        .saturating_sub(2)
        .min(sources.len().saturating_sub(shown));
    let height = shown as f32 * ROW + 16.;
    let x = (anchor.x - 12.).min(1880. - WIDTH);
    // Below the button, or above it when there's no room.
    let below = anchor.y + anchor.h + 14.;
    let y = if below + height > 1060. {
        anchor.y - 14. - height
    } else {
        below
    };
    let panel = Rect::new(x, y, WIDTH, height);
    out.shadow(panel, 22., 30., 8., 0.35);
    out.shape(panel, 22., c(0x1c2126, 0.96));
    out.border(panel, 22., 1., c(0xffffff, 0.12));
    let title_style = text(19.2, 600, 0.);
    let note_style = text(15.2, 500, 0.);
    for (row, (source, title, description)) in sources.iter().enumerate().skip(first).take(shown) {
        let rect = Rect::new(
            x + 8.,
            y + 8. + (row - first) as f32 * ROW,
            WIDTH - 16.,
            ROW,
        );
        let target = Target::MusicSourceItem(row);
        let lit = (state.focus == target && !state.pointer)
            || (state.pointer && state.hover == Some(target.clone()));
        let playing = source.as_ref() == Some(&state.preferences.music_source);
        if lit {
            out.shape(rect, 14., c(0xffffff, 0.94));
        }
        let ink = |alpha: f32| {
            if lit {
                c(0x2c2c2c, alpha)
            } else {
                c(0xffffff, alpha)
            }
        };
        let text_width = rect.w - 64.;
        let title = ellipsize(assets, title, title_style, text_width);
        out.text(
            &title,
            Rect::new(rect.x + 18., rect.y + 8., text_width, 26.),
            title_style,
            ink(if source.is_some() { 0.95 } else { 0.6 }),
            false,
        );
        if !description.is_empty() {
            let description = ellipsize(assets, description, note_style, text_width);
            out.text(
                &description,
                Rect::new(rect.x + 18., rect.y + 34., text_width, 20.),
                note_style,
                ink(0.6),
                false,
            );
        }
        if playing {
            out.icon(
                assets,
                "check",
                Rect::new(rect.x + rect.w - 40., rect.y + 20., 20., 20.),
                ink(0.9),
            );
        }
        out.control(target, rect, false);
    }
    // More above or below: a faint edge says so.
    if first > 0 {
        out.shape(
            Rect::new(x + 40., y + 3., WIDTH - 80., 2.),
            1.,
            c(0xffffff, 0.25),
        );
    }
    if first + shown < sources.len() {
        out.shape(
            Rect::new(x + 40., y + height - 5., WIDTH - 80., 2.),
            1.,
            c(0xffffff, 0.25),
        );
    }
}

/// The now-playing line's height, without its panel's margins.
const MUSIC_HEIGHT: f32 = 80.;

/// "Title … Artist" over a hairline that fills as the track plays, then back, play or pause,
/// next and music settings with the time on the right. With `interactive`, the buttons can be
/// chosen.
fn music_line(
    out: &mut Scene,
    state: &State,
    assets: &Assets,
    x: f32,
    y: f32,
    opacity: f32,
    interactive: bool,
) {
    let width = FORECAST_WIDTH;
    out.shape(
        Rect::new(x - 22., y - 14., width + 44., MUSIC_HEIGHT + 24.),
        30.,
        c(0x14171d, 0.42 * opacity.min(1.)),
    );
    let language = state.preferences.language;
    let shaded = |out: &mut Scene, value: &str, rect: Rect, style: TextStyle, alpha: f32| {
        out.text(
            value,
            Rect::new(rect.x, rect.y + 2., rect.w, rect.h),
            style,
            c(0x000000, 0.4 * opacity.min(1.)),
            false,
        );
        out.text(value, rect, style, c(0xffffff, alpha * opacity), false);
    };
    let title_style = text(19., 600, 0.);
    let artist_style = text(19., 500, 0.);
    match &state.music {
        Some(now) => {
            let artist = ellipsize(assets, &now.artist, artist_style, width * 0.42);
            let artist_width = assets.width(&artist, artist_style);
            let title = ellipsize(assets, &now.title, title_style, width - artist_width - 24.);
            shaded(out, &title, Rect::new(x, y, width, 26.), title_style, 0.95);
            shaded(
                out,
                &artist,
                Rect::new(x + width - artist_width, y, artist_width + 2., 26.),
                artist_style,
                0.7,
            );
        }
        None => shaded(
            out,
            language.t("musicStarting"),
            Rect::new(x, y, width, 26.),
            artist_style,
            0.7,
        ),
    }
    // The hairline, filled as far as the track has played.
    let line = Rect::new(x, y + 36., width, 2.);
    out.shape(line, 1., c(0xffffff, 0.22 * opacity));
    if let Some(now) = &state.music
        && now.duration > 0
    {
        let played = (now.position as f32 / now.duration as f32).min(1.);
        out.shape(
            Rect::new(x, line.y, width * played, 2.),
            1.,
            c(0xffffff, 0.85 * opacity),
        );
        let time = |seconds: u32| format!("{}:{:02}", seconds / 60, seconds % 60);
        let style = text(17., 500, 0.);
        let label = format!("{} / {}", time(now.position), time(now.duration));
        let label_width = assets.width(&label, style);
        shaded(
            out,
            &label,
            Rect::new(x + width - label_width, y + 52., label_width + 2., 24.),
            style,
            0.6,
        );
    }
    // A radio song has no length: the station shows where the time would.
    if let Some(now) = &state.music
        && now.duration == 0
        && !now.station.is_empty()
    {
        let style = text(17., 500, 0.);
        let label = ellipsize(assets, &now.station, style, (width - 410.).max(80.));
        let label_width = assets.width(&label, style);
        shaded(
            out,
            &label,
            Rect::new(x + width - label_width, y + 52., label_width + 2., 24.),
            style,
            0.6,
        );
    }
    // Back, play or pause, next; quieter, the level, louder; settings.
    let icons = [
        "music-back",
        if state.music_paused {
            "music-play"
        } else {
            "music-pause"
        },
        "music-next",
        "volume-down",
        "volume-up",
        "music-source",
        "gear",
    ];
    let offsets = [0., 46., 92., 150., 242., 300., 346.];
    let level = format!("{} %", (state.preferences.music_level * 100.).round());
    let level_style = text(17., 500, 0.);
    let level_width = assets.width(&level, level_style);
    shaded(
        out,
        &level,
        Rect::new(
            x - 6. + 216. - level_width / 2.,
            y + 52.,
            level_width + 2.,
            24.,
        ),
        level_style,
        0.75,
    );
    for (index, icon) in icons.iter().enumerate() {
        let button = Rect::new(x - 6. + offsets[index], y + 44., 40., 40.);
        let focused = interactive && state.focus == Target::Music(index) && !state.pointer;
        let hovered = interactive && state.pointer && state.hover == Some(Target::Music(index));
        if focused || hovered {
            out.pill(button, true, false);
        }
        let ink = if focused || hovered {
            c(0x2c2c2c, 1.)
        } else {
            c(0xffffff, 0.85 * opacity)
        };
        let size = if index >= 3 { 20. } else { 18. };
        out.icon(
            assets,
            icon,
            Rect::new(
                button.x + (button.w - size) / 2.,
                button.y + (button.h - size) / 2.,
                size,
                size,
            ),
            ink,
        );
        if interactive {
            out.control(Target::Music(index), button, false);
        }
    }
}

/// Plain soft-white digits with a faint drop shadow (Thin, Bold and Stacked clock styles).
/// The widest digit's width in this style: every digit's cell for steady clock digits.
fn digit_cell(assets: &Assets, style: TextStyle) -> f32 {
    ('0'..='9')
        .map(|digit| assets.width(&digit.to_string(), style))
        .fold(0., f32::max)
}

/// The time with every digit made the widest, for sizing before the digits are known.
fn steady(value: &str) -> String {
    value
        .chars()
        .map(|c| if c.is_ascii_digit() { '0' } else { c })
        .collect()
}

/// A time's width with every digit in a cell of the same width (tabular figures).
fn tabular_width(assets: &Assets, value: &str, style: TextStyle) -> f32 {
    let cell = digit_cell(assets, style);
    value
        .chars()
        .map(|c| {
            if c.is_ascii_digit() {
                cell
            } else {
                assets.width(&c.to_string(), style)
            }
        })
        .sum::<f32>()
        + 2.
}

/// A time split into its characters, each digit centred in a cell of the same width.
fn tabular(
    assets: &Assets,
    value: &str,
    style: TextStyle,
    x: f32,
    y: f32,
    height: f32,
) -> Vec<(String, Rect)> {
    let cell = digit_cell(assets, style);
    let mut left = x + 1.;
    value
        .chars()
        .map(|c| {
            let glyph = c.to_string();
            let own = assets.width(&glyph, style);
            let width = if c.is_ascii_digit() { cell } else { own };
            let rect = Rect::new(left + (width - own) / 2., y, own + 2., height);
            left += width;
            (glyph, rect)
        })
        .collect()
}

fn solid_text(out: &mut Scene, value: &str, rect: Rect, style: TextStyle, alpha: f32) {
    // Ambient raises the clock's prominence past 1; keep colours within full opacity.
    let alpha = alpha.min(1.);
    out.text(
        value.to_owned(),
        Rect::new(rect.x, rect.y + 4., rect.w, rect.h),
        style,
        c(0x000000, 0.14 * alpha),
        false,
    );
    out.text(value.to_owned(), rect, style, c(0xffffff, alpha), false);
}

/// An analog dial of `radius` around `centre`: hour and minute hands (no seconds hand, so it
/// changes once a minute like the digits), plus the face's marks.
fn analog_face(
    out: &mut Scene,
    face: ClockStyle,
    now: OffsetDateTime,
    centre: (f32, f32),
    radius: f32,
    opacity: f32,
) {
    use std::f32::consts::TAU;
    // Ambient raises prominence past 1; the brightest mark (0.95) then reaches full opacity.
    let opacity = opacity.min(1. / 0.95);
    let (cx, cy) = centre;
    let r = radius;
    // A bar from `inner` to `outer` along `angle` (clockwise from 12), `width` wide.
    let bar = |out: &mut Scene, angle: f32, inner: f32, outer: f32, width: f32, color: Color| {
        let middle = (inner + outer) / 2.;
        let (x, y) = (cx + angle.sin() * middle, cy - angle.cos() * middle);
        let length = outer - inner;
        out.draw.push(Draw::Rotated(
            Rect::new(x - width / 2., y - length / 2., width, length),
            width / 2.,
            angle,
            color,
        ));
    };
    let dot = |out: &mut Scene, x: f32, y: f32, size: f32, color: Color| {
        out.draw.push(Draw::Shape(
            Rect::new(x - size, y - size, size * 2., size * 2.),
            size,
            0.,
            color,
        ));
    };
    match face {
        ClockStyle::Ticks => {
            for hour in 0..12 {
                let angle = hour as f32 / 12. * TAU;
                let major = hour % 3 == 0;
                let (length, width, alpha) = if major {
                    (0.16, 0.035, 0.9)
                } else {
                    (0.08, 0.018, 0.5)
                };
                bar(
                    out,
                    angle,
                    r * (0.98 - length),
                    r * 0.98,
                    (r * width).max(2.),
                    c(0xffffff, alpha * opacity),
                );
            }
        }
        ClockStyle::Dots => {
            for hour in 0..12 {
                let angle = hour as f32 / 12. * TAU;
                let (size, alpha) = if hour % 3 == 0 {
                    (0.032, 0.9)
                } else {
                    (0.019, 0.5)
                };
                dot(
                    out,
                    cx + angle.sin() * r * 0.92,
                    cy - angle.cos() * r * 0.92,
                    (r * size).max(1.5),
                    c(0xffffff, alpha * opacity),
                );
            }
        }
        ClockStyle::Ring => {
            let stroke = (r * 0.012).max(2.);
            out.draw.push(Draw::Shape(
                Rect::new(cx - r, cy - r, r * 2., r * 2.),
                r,
                stroke,
                c(0xffffff, 0.38 * opacity),
            ));
            let numeral = text(r * 0.17, 450, 0.);
            for (hour, label) in [(0, "12"), (3, "3"), (6, "6"), (9, "9")] {
                let angle = hour as f32 / 12. * TAU;
                let (x, y) = (cx + angle.sin() * r * 0.76, cy - angle.cos() * r * 0.76);
                let (w, h) = (r * 0.5, r * 0.2);
                out.text(
                    label,
                    Rect::new(x - w / 2., y - h / 2., w, h),
                    numeral.leading(1.),
                    c(0xffffff, 0.85 * opacity),
                    true,
                );
            }
        }
        _ => {}
    }
    // Ring keeps its hands inside the numerals; Minimal has nothing else, so bolder hands.
    let (hour_len, minute_len, weight) = match face {
        ClockStyle::Ring => (0.46, 0.64, 1.),
        ClockStyle::Minimal => (0.52, 0.84, 1.25),
        _ => (0.52, 0.8, 1.),
    };
    let minutes = now.minute() as f32;
    let hours = (now.hour() % 12) as f32 + minutes / 60.;
    let hands = [
        (hours / 12. * TAU, r * hour_len, r * 0.06 * weight),
        (minutes / 60. * TAU, r * minute_len, r * 0.038 * weight),
    ];
    // A soft shadow under the hands keeps them readable on bright wallpapers.
    for (angle, length, width) in hands {
        let width = width.max(3.);
        let (sx, sy) = (0., r * 0.02 + 2.);
        let middle = (length - r * 0.08) / 2.;
        let (x, y) = (
            cx + sx + angle.sin() * middle,
            cy + sy - angle.cos() * middle,
        );
        out.draw.push(Draw::Rotated(
            Rect::new(
                x - width / 2.,
                y - (length + r * 0.08) / 2.,
                width,
                length + r * 0.08,
            ),
            width / 2.,
            angle,
            c(0x000000, 0.22 * opacity),
        ));
    }
    for (angle, length, width) in hands {
        bar(
            out,
            angle,
            -r * 0.08,
            length,
            width.max(3.),
            c(0xffffff, 0.92 * opacity),
        );
    }
    dot(out, cx, cy, (r * 0.05).max(4.), c(0xffffff, 0.95 * opacity));
}

/// Frosted-glass digits: a faint drop shadow, a translucent body that lets the wallpaper
/// through, and a sheen that fades from the top (stacked clipped passes, since text takes a
/// single colour). `opacity` scales all of it.
fn glass_text(out: &mut Scene, value: &str, rect: Rect, style: TextStyle, opacity: f32) {
    out.text(
        value.to_owned(),
        Rect::new(rect.x, rect.y + 4., rect.w, rect.h),
        style,
        c(0x000000, 0.10 * opacity),
        false,
    );
    out.text(
        value.to_owned(),
        rect,
        style,
        c(0xffffff, 0.5 * opacity),
        false,
    );
    for band in 0..8 {
        let depth = 0.12 + band as f32 * 0.06;
        out.draw.push(Draw::Clip(Some(Rect::new(
            rect.x - 4.,
            rect.y,
            rect.w + 8.,
            rect.h * depth,
        ))));
        out.text(
            value.to_owned(),
            rect,
            style,
            c(0xffffff, 0.045 * opacity),
            false,
        );
    }
    out.draw.push(Draw::Clip(None));
}

/// The ambient screen, layered over the page drawn as usual: Home fades out, the
/// wallpaper dims, and the clock block stays where Home shows it, growing a little more
/// prominent, until it starts gliding to a new spot each minute.
fn ambient(
    out: &mut Scene,
    state: &State,
    assets: &Assets,
    now: OffsetDateTime,
    content_start: usize,
) {
    let (ui, dim) = state.ambient_progress();
    out.fade(content_start, 1. - ui, 1.);
    out.controls.clear();
    // Dim enough to rest the panel while keeping a hint of the wallpaper.
    out.shape(Rect::new(0., 0., 1920., 1080.), 0., c(0x000000, 0.62 * dim));
    let prominence = 1. + 0.4 * dim;
    // The glass clock is already Home's own; otherwise it fades in with the change.
    let shown = if state.preferences.glass_clock {
        1.
    } else {
        ui
    };
    glass_clock(
        out,
        state,
        assets,
        now,
        Some(state.ambient_stops()),
        0.,
        prominence * shown,
    );
}

/// Waking from the ambient screen: the wallpaper brightens as the clock block glides home,
/// then the top bar fades back and the favourites rise into place. Reduced motion crossfades.
fn wake(
    out: &mut Scene,
    state: &State,
    assets: &Assets,
    now: OffsetDateTime,
    content_start: usize,
    header_start: usize,
    waking: crate::state::Waking,
) {
    let progress = state.wake_progress().unwrap_or(1.);
    let stage =
        |start: f32, length: f32| crate::state::ease(((progress - start) / length).clamp(0., 1.));
    // Home may not have finished fading out when woken: return from where it was.
    let shown = 1. - waking.ui;
    let back = |amount: f32| shown + (1. - shown) * amount;
    let end = out.draw.len();
    let (dim, homeward, clock_fade) = if state.preferences.reduced_motion {
        let amount = crate::state::ease(progress);
        out.fade_range(content_start, end, back(amount), 1.);
        (waking.dim * (1. - amount), 0., 1. - amount)
    } else {
        let rows = stage(0.45, 0.55);
        out.fade_range(content_start, header_start, back(rows), 1.);
        out.shift_range(content_start, header_start, 28. * (1. - rows));
        out.fade_range(header_start, end, back(stage(0.3, 0.5)), 1.);
        let clock_fade = if state.preferences.glass_clock {
            1.
        } else {
            1. - stage(0.3, 0.5)
        };
        (
            waking.dim * (1. - stage(0., 0.6)),
            stage(0., 0.85),
            clock_fade,
        )
    };
    // Dim the wallpaper beneath the returning interface rather than over it.
    out.draw.insert(
        content_start,
        Draw::Shape(
            Rect::new(0., 0., 1920., 1080.),
            0.,
            0.,
            c(0x000000, 0.62 * dim),
        ),
    );
    let opacity = (1. + 0.4 * dim) * clock_fade;
    if opacity > 0. {
        glass_clock(
            out,
            state,
            assets,
            now,
            Some(waking.stops),
            homeward,
            opacity,
        );
    }
}

/// The usual Home heading: date, greeting, weather and, when on, the 5-day forecast.
fn home_heading(out: &mut Scene, state: &State, assets: &Assets, now: OffsetDateTime) {
    let language = state.preferences.language;
    let s = state.scroll;
    let days = forecast_days(state);
    let forecast_height = if days.is_some() {
        FORECAST_HEIGHT + 20.
    } else {
        0.
    };
    let summary = state
        .preferences
        .show_weather
        .then(|| weather_summary_layout(state, assets));
    let shift = summary
        .as_ref()
        .map_or(0., |summary| (summary.height + 18.4) / 2.)
        + forecast_height / 2.;
    let top = 223.2 - shift - s;
    let date_height = if state.preferences.show_date {
        41.8
    } else {
        0.
    };
    if state.preferences.show_date {
        out.text(
            state.preferences.date_format.format(language, now),
            Rect::new(84., top, 1200., 24.),
            text(18.4, 600, 0.12),
            c(0xf5f5f5, 0.72),
            false,
        );
    }
    if state.preferences.show_greeting {
        let greeting = language.greeting(now.hour(), &state.preferences.greeting_name);
        let greeting_style = text(90.4, 500, -0.065).leading(1.05);
        let fitted = assets.fit_text(&greeting, greeting_style, 1500.);
        let height = 95. * fitted.size / greeting_style.size;
        out.text(
            &greeting,
            Rect::new(84., top + date_height + (95. - height) / 2., 1500., height),
            fitted,
            WHITE,
            false,
        );
    }
    if let Some(summary) = summary {
        let greeting_height = if state.preferences.show_greeting {
            94.92 + 18.4
        } else {
            0.
        };
        let summary_height = summary.height;
        weather_summary(
            out,
            state,
            assets,
            summary,
            top + date_height + greeting_height,
        );
        if let Some(days) = days {
            forecast_row(
                out,
                state,
                assets,
                days,
                84.,
                top + date_height + greeting_height + summary_height + 20.,
                1.,
            );
        }
    }
}

/// Favourites and inputs, below the heading.
fn home_content(out: &mut Scene, state: &State, assets: &Assets) {
    let language = state.preferences.language;
    // The wallpaper-first Home lowers the favourites and inputs; the greeting stays.
    let s = state.scroll - state.landing() * LANDING_DROP;
    out.text(
        language.t("favorites"),
        Rect::new(84., 478.5 - s, 1000., 31.),
        text(23.2, 550, -0.035).leading(1.3),
        WHITE,
        false,
    );
    if state.moving.is_some() {
        out.text(
            language.t("moveApps"),
            Rect::new(1686., 485. - s, 150., 24.),
            text(14.4, 400, 0.),
            c(0xdedede, 1.),
            true,
        );
    }
    let apps = state.apps();
    let names = state.preferences.show_home_names;
    let mut grid_height = FACE_HEIGHT;
    if state.loading && state.inventory.apps.is_empty() {
        for index in 0..6 {
            out.shape(
                Rect::new(
                    84. + index as f32 * GRID_PITCH,
                    544.8 - s,
                    270.,
                    FACE_HEIGHT,
                ),
                19.2,
                c(0xffffff, 0.06),
            );
        }
    } else if apps.is_empty() {
        let error = state.error.is_some() && state.inventory.apps.is_empty();
        empty(
            out,
            state,
            assets,
            EmptyState {
                rect: Rect::new(84., 533.6 - s, 1752., 258.7),
                icon: if error { "alert" } else { "heart" },
                title: if error {
                    language.t("aLittleHelp")
                } else {
                    language.t("makeFavorites")
                },
                hint: if error {
                    state.error.as_deref().unwrap_or("")
                } else {
                    language.t("pinHint")
                },
                action: Some(if error { Target::Retry } else { Target::Browse }),
            },
        );
        grid_height = 247.5;
    }
    if !apps.is_empty() {
        grid_height = FACE_HEIGHT
            + if names {
                18.4 + apps
                    .iter()
                    .map(|app| caption_height(state, assets, app, HOME_TILE_WIDTH))
                    .fold(58.24, f32::max)
            } else {
                0.
            };
    }
    // Like Apple TV's rows, the favourites run to the screen edge: the next tile shows cut off
    // at the right (and a scrolled-away one at the left), so it is clear the row continues.
    out.draw.push(Draw::Clip(Some(state.favorites_viewport())));
    // Soft edges: out to the right from the end of the sixth tile, and in from the left once
    // the row has scrolled.
    let left = if state.home_scroll > 0. {
        [HOME_FADE_LEFT, HOME_STRIP_LEFT]
    } else {
        [0., 0.]
    };
    out.draw.push(Draw::EdgeFadeX(Some([
        left[0],
        left[1],
        HOME_STRIP_RIGHT,
        HOME_FADE_RIGHT,
    ])));
    for (index, app) in apps.iter().enumerate() {
        tile(
            out,
            state,
            assets,
            app,
            Rect::new(
                84. + index as f32 * HOME_TILE_PITCH - state.home_scroll,
                544.8 - s,
                HOME_TILE_WIDTH,
                FACE_HEIGHT,
            ),
            names,
            false,
        );
    }
    out.draw.push(Draw::EdgeFadeX(None));
    out.draw.push(Draw::Clip(Some(state.content_viewport())));
    let input_y = 544.8 + grid_height + 41.6 - s;
    let inputs_start = out.draw.len();
    let inputs: Vec<_> = state
        .inventory
        .inputs
        .iter()
        .filter(|input| state.preferences.input_visible(input))
        .collect();
    if !inputs.is_empty() {
        out.text(
            language.t("inputsHeading"),
            Rect::new(84., input_y + 3.3, 1000., 31.),
            text(23.2, 550, -0.035).leading(1.3),
            WHITE,
            false,
        );
    }
    // LG TVs have at most four HDMI ports, so one row fits every model and
    // cards keep their size when Auto shows or hides an input.
    const COLUMNS: usize = 4;
    const GAP: f32 = 22.35;
    let width = (1752. - GAP * (COLUMNS - 1) as f32) / COLUMNS as f32;
    for (index, input) in inputs.iter().enumerate() {
        let rect = Rect::new(
            84. + (index % COLUMNS) as f32 * (width + GAP),
            input_y + 58.4 + (index / COLUMNS) as f32 * 126.4,
            width,
            104.,
        );
        let focused = state.focus == Target::Input(input.id.clone());
        out.shadow(
            rect,
            18.4,
            if focused { 34. } else { 4. },
            if focused { 14. } else { 1. },
            if focused { 0.4 } else { 0.01 },
        );
        out.draw.push(Draw::RoundedGradient(
            rect,
            18.4,
            if focused {
                c(0x30363c, 0.70)
            } else {
                c(0x20252b, 0.60)
            },
            if focused {
                c(0x242a30, 0.65)
            } else {
                c(0x171c22, 0.55)
            },
        ));
        out.border(
            rect,
            18.4,
            1.,
            c(0xffffff, if focused { 0.24 } else { 0.063 }),
        );
        let art = Rect::new(rect.x + 21., rect.y + 24., 56., 56.);
        out.draw.push(Draw::RoundedGradient(
            art,
            12.8,
            c(0xd6d6d6, 0.24),
            c(0xa0a0a0, 0.10),
        ));
        let icon = state.preferences.input_icon_shown(input);
        let size = if icon == "apple-tv" { 41.6 } else { 35.2 };
        out.icon(
            assets,
            &format!("input-{icon}"),
            Rect::new(
                art.x + (56. - size) / 2.,
                art.y + (56. - size) / 2.,
                size,
                size,
            ),
            c(0xdedede, 1.),
        );
        // Text starts after the 56px artwork and keeps its 21px inset on the right.
        // Each row has room for one line: shrink to a readable floor, then
        // ellipsize. Shrunk text stays centred on its row.
        let text_width = rect.w - 93. - 21.;
        let rows = [
            (
                state.preferences.input_title(input).to_owned(),
                text(24., 500, -0.03),
                18.,
                24.3,
                28.8,
                WHITE,
            ),
            (
                input_status(input, state.preferences.input_title(input), language),
                text(16.8, 400, 0.).leading(1.5),
                14.,
                57.4,
                25.2,
                c(0xe8e8e8, 0.48),
            ),
        ];
        for (row, (value, base, min, y, height, color)) in rows.into_iter().enumerate() {
            // The status line leads with a dot: green connected, amber connected but no
            // signal, gray no device or unknown.
            let dot = if row == 1 {
                out.shape(
                    Rect::new(rect.x + 93., rect.y + y + (height - 8.) / 2., 8., 8.),
                    4.,
                    c(input_status_color(input), 1.),
                );
                14.
            } else {
                0.
            };
            let (line, style) = assets.fit_line(&value, base, text_width - dot, min);
            let shift = (base.size - style.size) * base.line_height / 2.;
            out.text(
                line,
                Rect::new(
                    rect.x + 93. + dot,
                    rect.y + y + shift,
                    text_width - dot,
                    height,
                ),
                style,
                color,
                false,
            );
        }
        if focused {
            out.ring(rect, 18.4);
        }
        out.control(Target::Input(input.id.clone()), rect, true);
    }
    // Lowered, the inputs would show cut off at the bottom: they fade in as the row slides up.
    let landing = state.landing();
    if landing > 0. {
        out.fade(inputs_start, 1. - landing, 1.);
    }
    more_apps_hint(
        out,
        state,
        assets,
        if inputs.is_empty() {
            544.8 + grid_height - s
        } else {
            input_y + 58.4 + inputs.len().div_ceil(COLUMNS) as f32 * 126.4 - 22.4
        },
    );
}

/// The faint "More apps" and chevron under Home's last row: Down (or a click) opens the drawer.
fn more_apps_hint(out: &mut Scene, state: &State, assets: &Assets, bottom: f32) {
    use crate::model::MoreAppsHint;
    let on_app = matches!(state.focus, Target::App(_) | Target::Input(_)) && !state.pointer;
    let shown = match state.preferences.more_apps_hint {
        MoreAppsHint::Always => true,
        MoreAppsHint::Selected => on_app,
        MoreAppsHint::Off => false,
    };
    if !shown || state.moving.is_some() || state.apps().is_empty() {
        return;
    }
    let hovered = state.pointer && state.hover == Some(Target::MoreApps);
    let alpha = if hovered {
        0.7
    } else if on_app || state.focus == Target::MoreApps {
        0.36
    } else {
        0.24
    };
    let label = state.preferences.language.t("moreApps");
    let style = text(21., 600, 0.04);
    let width = assets.width(label, style) + 48.;
    let rect = Rect::new(960. - width / 2., bottom + 24., width, 58.);
    out.text(
        label,
        Rect::new(rect.x, rect.y + 2., rect.w, 26.),
        style,
        c(0xffffff, alpha),
        true,
    );
    out.icon(
        assets,
        "chevron-down",
        Rect::new(960. - 12., rect.y + 30., 24., 24.),
        c(0xffffff, alpha),
    );
    out.control(Target::MoreApps, rect, false);
}

struct WeatherSummary {
    height: f32,
    width: f32,
    icon: String,
    parts: Vec<(String, TextStyle, Color, Rect)>,
}
type WeatherPart = (String, TextStyle, Color, f32, f32);
fn weather_summary_layout(state: &State, assets: &Assets) -> WeatherSummary {
    let language = state.preferences.language;
    let base = text(23.2, 400, -0.025).leading(1.5);
    let mut parts = Vec::new();
    let mut icon = "location".to_owned();
    if let Some(place) = &state.preferences.weather_location {
        parts.push((place.name.clone(), base.weight(450), c(0xf5f5f5, 0.72)));
        parts.push(("·".into(), base, c(0xf5f5f5, 0.324)));
        if let Some(reading) = state.weather.reading(place) {
            let condition = weather::condition(reading);
            icon = format!("weather-{}", condition.icon);
            // An old reading is shown as such, never as the current temperature.
            let stale = state.weather.failed || state.weather.stale;
            parts.push((
                weather::format_temperature(
                    reading.temperature,
                    state.preferences.temperature_unit,
                ),
                base.weight(550),
                c(0xf5f5f5, if stale { 0.55 } else { 0.91 }),
            ));
            parts.push((language.t(condition.key).into(), base, c(0xf5f5f5, 0.58)));
            if stale {
                parts.push((
                    language.t("lastReading").into(),
                    text(15.08, 400, 0.).leading(1.5),
                    c(0xf2d5a5, 0.65),
                ));
            }
        } else {
            parts.push((
                if state.weather.loading {
                    language.t("loadingWeather")
                } else {
                    language.t("weatherUnavailable")
                }
                .into(),
                base,
                c(0xf5f5f5, 0.58),
            ));
        }
    } else {
        parts.push((
            language.t("setWeatherLocation").into(),
            base,
            c(0xf5f5f5, 0.72),
        ));
    }
    let mut rows: Vec<Vec<WeatherPart>> = vec![Vec::new()];
    let mut used = 0.;
    for (label, style, color) in parts {
        let measured_width = assets.width(&label, style);
        let width = measured_width.min(1714.4);
        // Use the same extra pixel as the rendered text rectangle. Counting
        // lines at the exact advance width can round into a phantom second
        // line even though the renderer displays the label on one line.
        let text_width = width + 1.;
        let lines = if measured_width <= text_width && !label.contains('\n') {
            1
        } else {
            assets.lines(&label, style, text_width)
        };
        let height = lines as f32 * style.size * style.line_height;
        if used > 0. && used + 11.2 + width > 1714.4 {
            rows.push(Vec::new());
            used = 0.;
        }
        rows.last_mut()
            .unwrap()
            .push((label, style, color, width, height));
        used += width + if used > 0. { 11.2 } else { 0. };
    }
    let mut positioned = Vec::new();
    let mut top = 1.6;
    let mut right: f32 = 0.;
    for row in rows {
        let height = row.iter().map(|part| part.4).fold(34.8, f32::max);
        let mut x = 121.6;
        for (label, style, color, width, item_height) in row {
            positioned.push((
                label,
                style,
                color,
                Rect::new(
                    x,
                    top + (height - item_height) / 2.,
                    width + 1.,
                    item_height,
                ),
            ));
            x += width + 11.2;
        }
        right = right.max(x - 11.2);
        top += height + 11.2;
    }
    WeatherSummary {
        height: top - 11.2 + 1.6,
        width: right - 84.,
        icon,
        parts: positioned,
    }
}
fn weather_summary(
    out: &mut Scene,
    state: &State,
    assets: &Assets,
    summary: WeatherSummary,
    y: f32,
) {
    let label_focus = summary.parts.first().map(|(_, style, _, rect)| {
        // The label's layout line box includes leading above and below the
        // text. Keep the focus ring snug to the label rather than the whole
        // weather row, which also contains the location icon.
        let leading = style.size * (style.line_height - 1.).max(0.);
        Rect::new(
            rect.x,
            y + rect.y + leading / 2.,
            rect.w,
            (rect.h - leading).max(style.size),
        )
    });
    out.icon(
        assets,
        &summary.icon,
        Rect::new(84., y + 5.8, 26.4, 26.4),
        c(0xdedede, 0.83),
    );
    for (label, style, color, rect) in summary.parts {
        out.text(
            label,
            Rect::new(rect.x, rect.y + y, rect.w, rect.h),
            style,
            color,
            false,
        );
    }
    if state.preferences.weather_location.is_none() {
        let rect = Rect::new(84., y, summary.width, summary.height);
        if state.focus == Target::WeatherConfigure
            && !state.pointer
            && let Some(label) = label_focus
        {
            out.border(label.inset(-5.), 8.6, 2., c(0xf0f0f0, 0.95));
        }
        out.control(Target::WeatherConfigure, rect, true);
    }
}

fn library(out: &mut Scene, state: &State, assets: &Assets) {
    if state.spotlight_tabs() && state.spotlight_open {
        // A dark scrim behind the posters so they stand out from the wallpaper.
        out.draw.push(Draw::RoundedGradient(
            Rect::new(0., 0., 1920., 1080.),
            0.,
            c(0x000000, 0.5),
            c(0x000000, 0.72),
        ));
        spotlight(out, state, assets);
    } else {
        library_grid(out, state, assets);
        library_toolbar(out, state, assets);
    }
    if state.spotlight_tabs() {
        drawer_tabs(out, state, assets);
    }
}

/// The drawer's Apps | Spotlight | Watchlist tabs, centred at the top (fork, with Spotlight
/// on). Their targets are DrawerTab 0, 1 and 3; 2 is the row chooser's button after them.
fn drawer_tabs(out: &mut Scene, state: &State, assets: &Assets) {
    let language = state.preferences.language;
    let labels = [language.t("apps"), "Spotlight", language.t("watchlist")];
    let widths = labels.map(|label| assets.width(label, text(20.8, 550, -0.02)) + 48.);
    let gap = 7.2;
    let mut x = (1920. - widths.iter().sum::<f32>() - gap * 2.) / 2.;
    for ((tab, label), width) in [0, 1, 3].into_iter().zip(labels).zip(widths) {
        let rect = Rect::new(x, 52., width, 56.);
        let chosen = match tab {
            0 => !state.spotlight_open,
            1 => state.spotlight_open && !state.watchlist_active,
            _ => state.spotlight_open && state.watchlist_active,
        };
        filter(out, state, Target::DrawerTab(tab), rect, label, chosen);
        x += width + gap;
    }
    // Beside the tabs while Spotlight shows: the row chooser.
    if state.spotlight_open {
        let rect = Rect::new(x, 52., 56., 56.);
        let focused = state.focus == Target::DrawerTab(2);
        out.pill(rect, focused, false);
        out.icon(
            assets,
            "settings",
            rect.inset(16.),
            if focused {
                c(0x2c2c2c, 1.)
            } else {
                c(0xeeeeee, 0.73)
            },
        );
        out.control(Target::DrawerTab(2), rect, false);
    }
}

/// `value` shortened with an ellipsis to fit `width` at `style`.
fn ellipsize(assets: &Assets, value: &str, style: TextStyle, width: f32) -> String {
    if assets.width(value, style) <= width {
        return value.to_owned();
    }
    let mut chars: Vec<char> = value.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let candidate = format!("{}…", chars.iter().collect::<String>().trim_end());
        if assets.width(&candidate, style) <= width {
            return candidate;
        }
    }
    "…".into()
}

/// Spotlight's card size and spacing.
const SPOTLIGHT_CARD: (f32, f32) = (180., 270.);
const SPOTLIGHT_GAP: f32 = 28.;
const SPOTLIGHT_ROW_PITCH: f32 = 404.;
const SPOTLIGHT_TOP: f32 = 164.8;
/// Cards whose position stays put before a row scrolls sideways.
const SPOTLIGHT_STEADY: usize = 6;

/// Where the showcase's rows start: the chosen row's title.
const SHOWCASE_ROWS_TOP: f32 = 600.;

/// The showcase's top: the chosen title's background art, name, facts, tagline and
/// description, over the wallpaper until the art arrives.
fn showcase_hero(out: &mut Scene, state: &State, assets: &Assets) {
    let (row, column) = state.showcase_card();
    let Some(item) = state
        .spotlight
        .rows
        .get(row)
        .and_then(|cards| cards.items.get(column))
    else {
        return;
    };
    if let Some(art) = &item.art {
        out.image(
            art.to_string_lossy().into_owned(),
            Rect::new(0., 0., 1920., 1080.),
            0.,
            false,
        );
        // Dimmed for the words, and dark below for the rows (gentler on the OLED too).
        out.shape(Rect::new(0., 0., 1920., 1080.), 0., c(0x000000, 0.35));
        out.draw.push(Draw::RoundedGradient(
            Rect::new(0., 320., 1920., 330.),
            0.,
            c(0x000000, 0.),
            c(0x000000, 0.88),
        ));
        out.shape(Rect::new(0., 650., 1920., 430.), 0., c(0x000000, 0.88));
    }
    // Words with a soft shadow, so they read over bright art.
    let words = |out: &mut Scene, value: &str, rect: Rect, style: TextStyle, alpha: f32| {
        out.text(
            value,
            Rect::new(rect.x + 2., rect.y + 2., rect.w, rect.h),
            style,
            c(0x000000, 0.55),
            false,
        );
        out.text(value, rect, style, c(0xffffff, alpha), false);
    };
    let title = text(54., 600, -0.02);
    words(
        out,
        &ellipsize(assets, &item.title, title, 1200.),
        Rect::new(84., 180., 1200., 70.),
        title,
        1.,
    );
    let mut facts = item.facts.clone();
    if item.progress > 0. && !item.subtitle.is_empty() {
        facts = if facts.is_empty() {
            item.subtitle.clone()
        } else {
            format!("{} · {facts}", item.subtitle)
        };
    }
    let mut y = 262.;
    if !facts.is_empty() {
        let style = text(22., 550, 0.);
        words(
            out,
            &ellipsize(assets, &facts, style, 1100.),
            Rect::new(84., y, 1100., 32.),
            style,
            0.85,
        );
        y += 44.;
    }
    if !item.tagline.is_empty() {
        let style = text(22., 500, 0.);
        words(
            out,
            &ellipsize(assets, &item.tagline, style, 1100.),
            Rect::new(84., y, 1100., 32.),
            style,
            0.8,
        );
        y += 44.;
    }
    if !item.summary.is_empty() {
        let style = text(21., 450, 0.).leading(1.45);
        // About three lines' worth, cut at a word.
        let mut summary = item.summary.replace('\n', " ");
        if summary.chars().count() > 260 {
            summary = summary.chars().take(260).collect();
            if let Some(space) = summary.rfind(' ') {
                summary.truncate(space);
            }
            summary.push('…');
        }
        words(out, &summary, Rect::new(84., y, 1000., 100.), style, 0.82);
    }
}

/// Spotlight: rows of Plex posters (Continue watching, Up next, Recently added).
fn spotlight(out: &mut Scene, state: &State, assets: &Assets) {
    let message = |out: &mut Scene, title: &str, detail: &str| {
        out.text(
            title,
            Rect::new(360., 420., 1200., 44.),
            text(32., 600, -0.02),
            WHITE,
            true,
        );
        out.text(
            detail,
            Rect::new(360., 476., 1200., 32.),
            text(20.8, 500, 0.),
            c(0xffffff, 0.72),
            true,
        );
    };
    let spot = &state.spotlight;
    if spot.rows.is_empty() {
        if !state.plex_ready {
            message(
                out,
                "Add your Plex token to see your Plex rows",
                "Open the phone page (Settings, Background, Upload from your phone), then Spotlight: Plex.",
            );
        } else if spot.loading || spot.loaded.is_none() {
            message(
                out,
                if state.watchlist_active {
                    "Loading your watchlist…"
                } else {
                    "Loading your Plex rows…"
                },
                "",
            );
        } else if let Some(error) = &spot.error {
            message(
                out,
                if state.watchlist_active {
                    "Your watchlist couldn't load"
                } else {
                    "Plex rows couldn't load"
                },
                error,
            );
        } else if state.watchlist_active {
            message(
                out,
                "Your watchlist is empty",
                "Add titles to your watchlist in Plex and they show up here.",
            );
        } else {
            message(
                out,
                "Nothing to show yet",
                "Start watching something in Plex.",
            );
        }
        return;
    }
    let (w, h) = SPOTLIGHT_CARD;
    let s = state.scroll;
    // Showcase: the chosen title fills the top; its row sits under it, the rest below.
    let showcase = state.preferences.spotlight_showcase;
    let (chosen_row, _) = state.showcase_card();
    if showcase {
        showcase_hero(out, state, assets);
    }
    // Rows scroll under the clock and tabs (or the showcase) without showing through them.
    let clip_top = if showcase {
        SHOWCASE_ROWS_TOP - 40.
    } else {
        132.
    };
    out.draw.push(Draw::Clip(Some(Rect::new(
        0.,
        clip_top,
        1920.,
        1080. - clip_top,
    ))));
    for (row_index, row) in spot.rows.iter().enumerate() {
        let top = if showcase {
            SHOWCASE_ROWS_TOP + (row_index as f32 - chosen_row as f32) * SPOTLIGHT_ROW_PITCH
        } else {
            SPOTLIGHT_TOP + row_index as f32 * SPOTLIGHT_ROW_PITCH - s
        };
        let column = spot.columns.get(row_index).copied().unwrap_or(0);
        let first = column.saturating_sub(SPOTLIGHT_STEADY);
        // In the showcase, rows above the chosen one are hidden behind it, captions too.
        if top > 1080.
            || top + SPOTLIGHT_ROW_PITCH < clip_top
            || (showcase && row_index < chosen_row)
        {
            // Off screen: not drawn, but its cards stay focusable, so Up and Down reach them
            // and scrolling brings them into view.
            for index in first..row.items.len() {
                let x = 84. + (index - first) as f32 * (w + SPOTLIGHT_GAP);
                if x > 1920. {
                    break;
                }
                out.control(
                    Target::SpotlightCard(row_index, index),
                    Rect::new(x, top + 52., w, h + 66.),
                    true,
                );
            }
            continue;
        }
        out.text(
            &row.title,
            Rect::new(84., top, 900., 36.),
            text(26., 600, -0.02),
            WHITE,
            false,
        );
        for (index, item) in row.items.iter().enumerate().skip(first) {
            let x = 84. + (index - first) as f32 * (w + SPOTLIGHT_GAP);
            if x > 1920. {
                break;
            }
            let rect = Rect::new(x, top + 52., w, h);
            let target = Target::SpotlightCard(row_index, index);
            let focused = state.focus == target;
            out.shadow(rect, 12., 14., 4., if focused { 0.3 } else { 0.18 });
            match &item.poster {
                Some(poster) => out.image(poster.to_string_lossy().into_owned(), rect, 12., false),
                None => {
                    out.shape(rect, 12., c(0x1c2126, 0.92));
                    out.text(
                        &item.title,
                        Rect::new(rect.x + 12., rect.y + h / 2. - 30., w - 24., 60.),
                        text(19.2, 600, -0.01).leading(1.25),
                        c(0xffffff, 0.85),
                        true,
                    );
                }
            }
            // Where it opens, in the corner: the service's logo from Plex; PlxNative's own icon
            // for library titles it opens; otherwise Plex's chevron (also for services whose
            // logo hasn't arrived).
            let badge = Rect::new(rect.x + w - 54., rect.y + 10., 44., 44.);
            let destination = state.card_destination(row, item);
            let offer_logo = match &destination {
                crate::state::CardDestination::Service(offer, _) => offer.logo.as_ref(),
                _ => None,
            };
            let opener = match destination {
                crate::state::CardDestination::PlxNative(_) => Some(crate::state::PLXNATIVE_APP),
                crate::state::CardDestination::Nuvio(_) => Some(crate::state::NUVIO_APP),
                _ => None,
            };
            let plxnative = opener.and_then(|id| {
                state
                    .inventory
                    .apps
                    .iter()
                    .find(|app| app.id == id)
                    .and_then(|app| app.icon.as_ref())
                    .and_then(|source| assets.artwork.get(source))
            });
            match (offer_logo, plxnative) {
                (Some(logo), _) => {
                    out.shadow(badge, 10., 8., 2., 0.35);
                    out.image(logo.to_string_lossy().into_owned(), badge, 10., false);
                }
                (None, Some(image)) => {
                    let wide = Rect::new(rect.x + w - 82., rect.y + 10., 72., 40.5);
                    out.shadow(wide, 10., 8., 2., 0.35);
                    out.draw.push(Draw::AppImage(image, wide, 10., [1.; 4]));
                }
                (None, None) => {
                    out.shadow(badge, 10., 8., 2., 0.35);
                    out.shape(badge, 10., c(0x1f1f1f, 1.));
                    out.icon(assets, "plex-chevron", badge.inset(9.), c(0xebaf00, 1.));
                }
            }
            if item.progress > 0. {
                let bar = Rect::new(rect.x + 10., rect.y + h - 16., w - 20., 6.);
                out.shape(bar, 3., c(0x000000, 0.55));
                out.shape(
                    Rect::new(bar.x, bar.y, (bar.w * item.progress).max(6.), bar.h),
                    3.,
                    c(0xebaf00, 1.),
                );
            }
            if focused {
                out.border(rect.inset(-4.), 15., 3., WHITE);
            } else {
                out.border(rect, 12., 1., c(0xffffff, 0.086));
            }
            let label = text(18.4, 600, -0.01);
            out.text(
                ellipsize(assets, &item.title, label, w),
                Rect::new(x, rect.y + h + 12., w, 26.),
                label,
                c(0xffffff, if focused { 1. } else { 0.85 }),
                false,
            );
            out.text(
                ellipsize(assets, &item.subtitle, text(16., 500, 0.), w),
                Rect::new(x, rect.y + h + 38., w, 24.),
                text(16., 500, 0.),
                c(0xffffff, 0.6),
                false,
            );
            // The caption belongs to the card, so scrolling reveals it too.
            out.control(target, Rect::new(rect.x, rect.y, w, h + 66.), true);
        }
    }
    out.draw.push(Draw::Clip(None));
}

fn library_toolbar(out: &mut Scene, state: &State, assets: &Assets) {
    let language = state.preferences.language;
    let toolbar = state.drawer_toolbar();
    let mut x = 84.;
    for (index, label) in CATEGORIES.into_iter().enumerate().filter(|_| toolbar) {
        let label = language.category(label);
        let width = assets.width(label, text(20.8, 550, -0.02)) + 40.;
        let rect = Rect::new(x, 164.8, width, 56.);
        filter(
            out,
            state,
            Target::Filter(index + 1),
            rect,
            label,
            state.filter == index + 1,
        );
        x += width + 7.2;
    }
    if state.hidden_count() > 0 {
        let label = language.format("hidden", &[("count", &state.hidden_count().to_string())]);
        let rect = Rect::new(
            x,
            164.8,
            assets.width(&label, text(20.8, 550, -0.02)) + 40.,
            56.,
        );
        filter(
            out,
            state,
            Target::Filter(5),
            rect,
            &label,
            state.filter == 5,
        );
        x += rect.w + 7.2;
    }
    if state.filter != 0 {
        let rect = Rect::new(x, 164.8, 56., 56.);
        let focused = state.focus == Target::ClearFilter;
        out.pill(rect, focused, false);
        out.icon(
            assets,
            "close",
            rect.inset(16.),
            if focused {
                c(0x2c2c2c, 1.)
            } else {
                c(0xeeeeee, 0.73)
            },
        );
        out.control(Target::ClearFilter, rect, false);
    }
    if !toolbar {
        return;
    }
    let search = Rect::new(1532., 164.8, 304., 56.);
    let focused = matches!(state.focus, Target::Search | Target::ClearSearch);
    out.shape(
        search,
        48.,
        if focused {
            c(0x303438, 1.)
        } else {
            c(0x171c20, 0.72)
        },
    );
    out.border(
        search,
        48.,
        1.,
        c(0xffffff, if focused { 0.70 } else { 0.07 }),
    );
    if focused {
        out.border(search.inset(-3.), 51., 3., c(0xffffff, 0.063));
    }
    out.icon(
        assets,
        "search",
        Rect::new(search.x + 19.4, search.y + 18.4, 19.2, 19.2),
        c(0xeeeeee, 0.73),
    );
    out.text(
        if state.query.is_empty() {
            language.t("findApp")
        } else {
            &state.query
        },
        Rect::new(
            search.x + 49.8,
            search.y + (search.h - 29.12) / 2.,
            if state.query.is_empty() { 234. } else { 202. },
            29.12,
        ),
        text(20.8, 550, -0.02).leading(1.4),
        c(0xeeeeee, if state.query.is_empty() { 0.73 } else { 1. }),
        false,
    );
    out.control(Target::Search, search, false);
    if !state.query.is_empty() {
        let clear = Rect::new(search.x + search.w - 45.8, search.y + 14.8, 26.4, 26.4);
        out.shape(clear, 13.2, c(0xffffff, 0.055));
        out.icon(assets, "close", clear.inset(5.2), WHITE);
        if state.focus == Target::ClearSearch {
            out.border(clear.inset(-2.), 15.2, 2., WHITE);
        }
        out.control(Target::ClearSearch, clear, false);
    }
}

fn library_grid(out: &mut Scene, state: &State, assets: &Assets) {
    let language = state.preferences.language;
    // Without a top row the grid starts where the filters used to sit.
    let top = if state.drawer_top().is_some() {
        270.4
    } else {
        176.
    };
    let s = state.scroll;
    let favorites = state.preferences.favorites(&state.inventory.apps);
    let apps = state.apps();
    if apps.is_empty() {
        let title = if state.loading {
            language.t("findingApps")
        } else if !state.query.is_empty() {
            language.t("noMatches")
        } else if state.filter == 5 {
            language.t("noHidden")
        } else {
            language.t("roomForNew")
        };
        let hint = state.error.clone().unwrap_or_else(|| {
            if !state.query.is_empty() {
                language.format("noMatchesHint", &[("query", &state.query)])
            } else if state.filter == 5 {
                language.t("hiddenHint").into()
            } else {
                language.t("noCategoryApps").into()
            }
        });
        empty(
            out,
            state,
            assets,
            EmptyState {
                rect: Rect::new(84., top - 11.2 - s, 1752., 304.),
                icon: "grid",
                title,
                hint: &hint,
                action: state.error.as_ref().map(|_| Target::Retry),
            },
        );
    }
    let mut y = top;
    let names = state.preferences.show_app_names;
    for row in apps.chunks(APPS_COLUMNS) {
        let row_height = FACE_HEIGHT
            + if names {
                18.4 + row
                    .iter()
                    .map(|app| caption_height(state, assets, app, 270.))
                    .fold(58.24, f32::max)
            } else {
                0.
            };
        for (column, app) in row.iter().enumerate() {
            tile(
                out,
                state,
                assets,
                app,
                Rect::new(84. + column as f32 * GRID_PITCH, y - s, 270., FACE_HEIGHT),
                names,
                favorites.contains(&app.id),
            );
        }
        y += row_height + 38.4;
    }
}

fn filter(out: &mut Scene, state: &State, target: Target, rect: Rect, label: &str, selected: bool) {
    let focused = state.focus == target;
    out.pill(rect, focused, selected);
    if selected && !focused {
        out.border(rect, rect.h / 2., 1.5, c(0xffffff, 0.35));
    }
    out.text(
        label,
        Rect::new(rect.x, rect.y + (rect.h - 29.12) / 2., rect.w, 29.12),
        text(20.8, 550, -0.02).leading(1.4),
        if focused {
            c(0x2c2c2c, 1.)
        } else {
            c(0xeeeeee, if selected { 1. } else { 0.73 })
        },
        true,
    );
    out.control(target, rect, false);
}

/// The existing System status card owns the only update action.
fn update_value(state: &State) -> String {
    use crate::update::{InstallStatus, Status};
    let language = state.preferences.language;
    match &state.update {
        InstallStatus::Idle => {
            if let Some(version) = &state.available_update {
                language.format("installUpdate", &[("version", version)])
            } else {
                language
                    .t(if state.update_status == Status::Checking {
                        "checkingUpdates"
                    } else {
                        "checkAgain"
                    })
                    .to_owned()
            }
        }
        InstallStatus::Downloading(percent) => {
            language.format("updateDownloading", &[("percent", &percent.to_string())])
        }
        InstallStatus::Installing(_) => language.t("updateInstalling").to_owned(),
        InstallStatus::Failed(_) => language.t("updateFailed").to_owned(),
    }
}

/// System → App updates' value: what's waiting, or what's happening.
fn app_updates_value(state: &State) -> Option<String> {
    use crate::update::Status;
    let language = state.preferences.language;
    if let Some(entry) = state
        .app_updates
        .entries
        .iter()
        .find(|entry| entry.phase.busy())
    {
        return Some(app_update_phase(language, &entry.phase));
    }
    let count = state.app_updates_available();
    if count > 0 {
        return Some(language.format("appUpdatesCount", &[("count", &count.to_string())]));
    }
    match state.app_updates.status {
        Status::Unchecked => None,
        Status::Checking => Some(language.t("checkingUpdates").to_owned()),
        Status::Checked => Some(language.t("appUpToDate").to_owned()),
        Status::Failed => Some(language.t("updateCheckFailed").to_owned()),
    }
}

fn app_update_phase(language: Language, phase: &crate::app_updates::Phase) -> String {
    use crate::app_updates::Phase;
    match phase {
        Phase::Downloading(percent) => {
            language.format("updateDownloading", &[("percent", &percent.to_string())])
        }
        Phase::Verifying => language.t("updateVerifying").to_owned(),
        Phase::Installing => language.t("updateInstalling").to_owned(),
        Phase::Updated(version) => language.format("appUpdatedTo", &[("version", version)]),
        Phase::Failed(error) => error.clone(),
        Phase::Idle => String::new(),
    }
}

/// System → App updates: each installed app Lume looks after, Check again, and how it works.
fn app_updates_settings(out: &mut Scene, state: &State, assets: &Assets) {
    use crate::app_updates::{Phase, SOURCES};
    use crate::update::Status;
    let language = state.preferences.language;
    let s = state.scroll;
    let mut y = 164.8;
    for index in state.watched_apps() {
        let source = &SOURCES[index];
        let entry = &state.app_updates.entries[index];
        let installed = state.installed_version(source.id).unwrap_or("?");
        let offer = state.app_update_offer(index);
        let current = language.format("currentVersion", &[("current", installed)]);
        let description = match (&entry.phase, offer) {
            (Phase::Idle, Some(latest)) => language.format(
                "updateVersions",
                &[("current", installed), ("latest", latest)],
            ),
            (Phase::Idle, None) if entry.error.is_some() => {
                format!("{current} · {}", language.t("updateCheckFailed"))
            }
            (Phase::Idle, None) if entry.latest.is_some() => {
                format!("{current} · {}", language.t("appUpToDate"))
            }
            (Phase::Idle, None) => current,
            (phase, _) => app_update_phase(language, phase),
        };
        // A failure's text comes from the TV or Homebrew Channel and can run long.
        let description = ellipsize(assets, &description, text(15.2, 400, 0.), 1000.);
        let value = match (&entry.phase, offer) {
            (Phase::Failed(_), Some(_)) => Some(language.t("updateFailed").to_owned()),
            // Quick Menu is updated with its own installer over SSH, never from Lume.
            (Phase::Idle, Some(_)) if !source.installs() => {
                Some(language.t("updateOverSsh").to_owned())
            }
            (Phase::Idle, Some(latest)) => {
                Some(language.format("installUpdate", &[("version", latest)]))
            }
            _ => None,
        };
        let icon = match &entry.phase {
            Phase::Failed(_) => "alert",
            phase if phase.busy() => "refresh",
            Phase::Idle if offer.is_some() => "arrow",
            _ => "check",
        };
        row(
            out,
            state,
            assets,
            Row {
                target: Target::AppUpdate(index),
                rect: Rect::new(640., y - s, 1120., 90.7),
                title: source.name,
                icon: Some(icon),
                value: value.as_deref(),
                description: Some(&description),
                selected: false,
                chevron: false,
            },
        );
        y += 102.7;
    }
    y += 16.;
    row(
        out,
        state,
        assets,
        Row {
            target: Target::CheckAppUpdates,
            rect: Rect::new(640., y - s, 1120., 72.),
            title: language.t(if state.app_updates.status == Status::Checking {
                "checkingUpdates"
            } else {
                "checkAgain"
            }),
            icon: Some("refresh"),
            value: None,
            description: None,
            selected: false,
            chevron: false,
        },
    );
    out.text(
        language.t("appUpdatesNote"),
        Rect::new(664.2, y + 72. + 24. - s, 1072., 90.),
        text(17.6, 400, 0.).leading(1.5),
        c(0xeeeeee, 0.6),
        false,
    );
}

/// The dot that says an update is waiting (on the gear, and on System in the sidebar).
fn update_dot(out: &mut Scene, at: (f32, f32)) {
    let dot = Rect::new(at.0, at.1, 12., 12.);
    out.shape(dot.inset(-2.5), 8.5, c(0x101520, 0.85));
    out.shape(dot, 6., c(0xff6a55, 1.));
}

struct Row<'a> {
    target: Target,
    rect: Rect,
    title: &'a str,
    icon: Option<&'a str>,
    value: Option<&'a str>,
    description: Option<&'a str>,
    selected: bool,
    chevron: bool,
}
fn rotation_value_width(assets: &Assets, language: Language) -> f32 {
    crate::wallpaper_cycle::Interval::ALL
        .map(crate::wallpaper_cycle::Interval::label_key)
        .into_iter()
        .chain(["stateOff"])
        .map(|key| assets.width(language.t(key), text(18.4, 450, 0.)))
        .fold(0., f32::max)
        .ceil()
}

fn gradient_value_width(assets: &Assets, language: Language) -> f32 {
    [
        "stateOff",
        "gradientLight",
        "gradientMedium",
        "gradientStrong",
    ]
    .into_iter()
    .map(|key| assets.width(language.t(key), text(18.4, 450, 0.)))
    .fold(0., f32::max)
    .ceil()
}

fn row(out: &mut Scene, state: &State, assets: &Assets, row: Row<'_>) {
    let focused = state.focus == row.target;
    let bright = focused;
    let radius = if row.description.is_some() { 20. } else { 48. };
    if bright {
        out.draw.push(Draw::RoundedGradient(
            row.rect,
            radius,
            c(0xfafafa, 1.),
            c(0xe5e5e5, 1.),
        ));
    } else {
        settings_surface(out, row.rect, radius);
    }
    let color = if bright {
        c(0x2c2c2c, 1.)
    } else {
        c(0xeeeeee, 0.73)
    };
    let mut x = row.rect.x + 24.2;
    if let Some(icon) = row.icon {
        out.icon(
            assets,
            icon,
            Rect::new(x, row.rect.y + (row.rect.h - 23.2) / 2., 23.2, 23.2),
            if bright {
                c(0x444444, 1.)
            } else {
                c(0xe4e4e4, 0.61)
            },
        );
        x += 39.2;
    }
    let title_y = row.rect.y
        + if row.description.is_some() {
            17.
        } else {
            (row.rect.h - 29.12) / 2.
        };
    // In Background → Options these are full-width rows, so their values size like any other.
    let compact_value_width = match row.target {
        _ if state.subpage == Some(Subpage::WallpaperOptions) => None,
        Target::WallpaperCycle => Some(rotation_value_width(assets, state.preferences.language)),
        Target::WallpaperGradient => Some(gradient_value_width(assets, state.preferences.language)),
        _ => None,
    };
    // Values size to their text (at least the classic 170 px, at most 420 px), so longer
    // ones like "Night until 6:47 AM" or "pulseaudio · playing" are never cut off.
    let measured_value_width = row
        .value
        .map(|value| (assets.width(value, text(18.4, 450, 0.)) + 2.).clamp(170., 420.));
    let right_inset = if let Some(width) = compact_value_width {
        width + 24.2 + 24.
    } else if let Some(width) = measured_value_width {
        width + 40.
    } else if matches!(
        row.target,
        Target::UploadWallpaper | Target::WallpaperCycle | Target::DiscoverOpen
    ) {
        24.2
    } else if row.target == Target::WallpaperOptions {
        44.
    } else {
        64.
    };
    let title_width = row.rect.w - (x - row.rect.x) - right_inset;
    let title_height = if row.description.is_some() {
        assets.lines(row.title, text(20.8, 550, -0.02), title_width) as f32 * 29.12
    } else {
        29.12
    };
    out.text(
        row.title,
        Rect::new(x, title_y, title_width, title_height),
        text(20.8, 550, -0.02).leading(1.4),
        color,
        false,
    );
    if let Some(description) = row.description {
        out.text(
            description,
            Rect::new(
                x,
                title_y + title_height + 4.8,
                row.rect.w - 100.,
                (row.rect.h - 34. - title_height - 4.8).max(22.8),
            ),
            text(15.2, 400, 0.).leading(1.5),
            if bright {
                c(0x555555, 1.)
            } else {
                c(0xf5f5f5, 0.56)
            },
            false,
        );
    }
    if let Some(value) = row.value {
        let value_width = compact_value_width.or(measured_value_width).unwrap_or(170.);
        out.text(
            value,
            Rect::new(
                row.rect.x + row.rect.w - value_width - 24.2 - if row.chevron { 34.4 } else { 0. },
                row.rect.y + (row.rect.h - 23.) / 2.,
                value_width,
                24.,
            ),
            text(18.4, 450, 0.).right(),
            if bright {
                c(0x444444, 1.)
            } else {
                c(0xeeeeee, 0.73)
            },
            false,
        );
    }
    if row.chevron || row.selected {
        out.icon(
            assets,
            if row.selected { "check" } else { "right" },
            Rect::new(
                row.rect.x + row.rect.w - 42.6,
                row.rect.y + (row.rect.h - 18.4) / 2.,
                18.4,
                18.4,
            ),
            if bright {
                c(0x444444, 1.)
            } else {
                c(0xe4e4e4, 0.61)
            },
        );
    }
    let scrollable = !matches!(
        row.target,
        Target::UploadWallpaper
            | Target::WallpaperOptions
            | Target::WallpaperCycle
            | Target::WallpaperGradient
            | Target::WallpaperCollection
            | Target::DiscoverOpen
    );
    out.control(row.target, row.rect, scrollable);
}

fn weather_settings(out: &mut Scene, state: &State, assets: &Assets) {
    let language = state.preferences.language;
    let s = state.scroll;
    row(
        out,
        state,
        assets,
        Row {
            target: Target::WeatherToggle,
            rect: Rect::new(640., 164.8 - s, 1120., 72.),
            title: language.t("showWidget"),
            icon: Some("eye"),
            value: Some(if state.preferences.show_weather {
                language.t("stateOn")
            } else {
                language.t("stateOff")
            }),
            description: None,
            selected: false,
            chevron: false,
        },
    );
    let city = state
        .preferences
        .weather_location
        .as_ref()
        .map(|place| place.name.as_str());
    let style = text(18.4, 450, 0.).leading(1.4);
    let city_lines = city.map_or(1, |city| assets.lines(city, style, 450.));
    let height = (34. + city_lines as f32 * 25.76).max(72.);
    let rect = Rect::new(640., 264.8 - s, 1120., height);
    row(
        out,
        state,
        assets,
        Row {
            target: Target::WeatherLocation,
            rect,
            title: language.t("location"),
            icon: Some("location"),
            value: None,
            description: None,
            selected: false,
            chevron: true,
        },
    );
    if let Some(city) = city {
        out.text(
            city,
            Rect::new(
                rect.x + rect.w - 508.6,
                rect.y + (height - city_lines as f32 * 25.76) / 2.,
                450.,
                city_lines as f32 * 25.76,
            ),
            style.right(),
            if state.focus == Target::WeatherLocation {
                c(0x444444, 1.)
            } else {
                c(0xeeeeee, 0.73)
            },
            false,
        );
    }
    let y = rect.y + height + 12.;
    row(
        out,
        state,
        assets,
        Row {
            target: Target::WeatherTemperature,
            rect: Rect::new(640., y, 1120., 72.),
            title: language.t("temperature"),
            icon: Some("thermometer"),
            value: Some(state.preferences.temperature_unit.symbol()),
            description: None,
            selected: false,
            chevron: true,
        },
    );
    row(
        out,
        state,
        assets,
        Row {
            target: Target::WeatherForecast,
            rect: Rect::new(640., y + 84., 1120., 72.),
            title: language.t("fiveDayForecast"),
            icon: Some("weather-partly-cloudy"),
            value: Some(if state.preferences.show_forecast {
                language.t("stateOn")
            } else {
                language.t("stateOff")
            }),
            description: None,
            selected: false,
            chevron: false,
        },
    );
}

fn location_settings(out: &mut Scene, state: &State, assets: &Assets) {
    let language = state.preferences.language;
    let mut y = 164.8 - state.scroll;
    if let Some(place) = &state.preferences.weather_location {
        let rect = Rect::new(640., y, 1120., 76.2);
        out.shape(rect, 20., c(0x171c20, 0.72));
        out.border(rect, 20., 1., c(0xffffff, 0.04));
        out.icon(
            assets,
            "location",
            Rect::new(664.2, y + 29.1, 18., 18.),
            c(0xcccccc, 1.),
        );
        out.text(
            &place.name,
            Rect::new(698.2, y + 17., 920., 25.),
            text(18.4, 500, 0.),
            WHITE,
            false,
        );
        out.text(
            place.detail(),
            Rect::new(698.2, y + 42.3, 920., 22.),
            text(14.4, 400, 0.),
            c(0xf5f5f5, 0.56),
            false,
        );
        let clear = Rect::new(1695.8, y + 18.1, 40., 40.);
        out.shape(clear, 20., c(0x23282c, 0.5));
        out.border(clear, 20., 1., c(0xffffff, 0.07));
        out.icon(assets, "close", clear.inset(12.), WHITE);
        if state.focus == Target::WeatherClear {
            out.border(clear.inset(-2.), 22., 2., c(0xf0f0f0, 0.95));
        }
        out.control(Target::WeatherClear, clear, true);
        y += 96.2;
    }
    let query = Rect::new(640., y, 1044., 64.);
    let focused = state.focus == Target::WeatherQuery;
    out.shape(
        query,
        48.,
        if focused {
            c(0x303438, 1.)
        } else {
            c(0x171c20, 0.72)
        },
    );
    out.border(
        query,
        48.,
        1.,
        c(0xffffff, if focused { 0.70 } else { 0.07 }),
    );
    if focused {
        out.border(query.inset(-3.), 51., 3., c(0xffffff, 0.063));
    }
    out.icon(
        assets,
        "search",
        Rect::new(664.2, y + 21.2, 21.6, 21.6),
        c(0xeeeeee, 0.73),
    );
    out.text(
        if state.weather.query.is_empty() {
            language.t("cityPostcode")
        } else {
            &state.weather.query
        },
        Rect::new(699.4, y + 20.9, 950., 24.),
        text(18.4, 400, -0.02),
        c(0xeeeeee, 0.73),
        false,
    );
    out.control(Target::WeatherQuery, query, true);
    let search = Rect::new(1696., y, 64., 64.);
    out.shape(search, 32., c(0x171c20, 0.72));
    out.border(search, 32., 1., c(0xffffff, 0.07));
    out.icon(
        assets,
        if state.weather.searching {
            "refresh"
        } else {
            "search"
        },
        search.inset(20.8),
        WHITE,
    );
    if state.focus == Target::WeatherSearch {
        out.border(search.inset(-7.), 39., 2., c(0xf0f0f0, 0.95));
    }
    out.control(Target::WeatherSearch, search, true);
    y += 84.;
    if state.weather.searching || state.weather.message.is_some() {
        out.text(
            if state.weather.searching {
                language.t("searching")
            } else {
                language.t(state.weather.message.as_deref().unwrap_or(""))
            },
            Rect::new(664.2, y, 1071.6, 58.),
            text(16., 400, 0.).leading(1.5),
            c(0xe0e0e0, 0.68),
            false,
        );
    }
    for (index, place) in state.weather.results.iter().enumerate() {
        let detail = place.detail();
        let height = (34.
            + assets.lines(&place.name, text(20.8, 550, -0.02), 992.6) as f32 * 29.12
            + 4.8
            + assets.lines(&detail, text(15.2, 400, 0.), 1020.) as f32 * 22.8)
            .max(90.7);
        let rect = Rect::new(640., y, 1120., height);
        row(
            out,
            state,
            assets,
            Row {
                target: Target::WeatherResult(index),
                rect,
                title: &place.name,
                icon: Some("location"),
                value: None,
                description: Some(&detail),
                selected: false,
                chevron: false,
            },
        );
        if state
            .preferences
            .weather_location
            .as_ref()
            .is_some_and(|saved| saved.key() == place.key())
        {
            out.icon(
                assets,
                "check",
                Rect::new(1717.4, y + (height - 18.4) / 2., 18.4, 18.4),
                if state.focus == Target::WeatherResult(index) {
                    c(0x444444, 1.)
                } else {
                    c(0xe4e4e4, 0.61)
                },
            );
        }
        y += height + 12.;
    }
}

fn settings(out: &mut Scene, state: &State, assets: &Assets, now: OffsetDateTime) {
    settings_content(out, state, assets, now);
    settings_sidebar(out, state, assets);
}

fn settings_sidebar(out: &mut Scene, state: &State, assets: &Assets) {
    let language = state.preferences.language;
    for (position, index) in crate::state::SECTION_ORDER.into_iter().enumerate() {
        let label = language.t(crate::state::SECTION_KEYS[index]);
        let rect = Rect::new(160., 164.8 + position as f32 * 84., 403.2, 72.);
        let focused = state.focus == Target::Sidebar(index);
        out.pill(rect, focused, state.section == index);
        let color = if focused {
            c(0x2c2c2c, 1.)
        } else if state.section == index {
            WHITE
        } else {
            c(0xeeeeee, 0.73)
        };
        if state.section == index && state.subpage.is_some() {
            let nested_path = match &state.subpage {
                Some(Subpage::DateFormat) => {
                    Some(vec![language.t("date"), language.t("dateFormat")])
                }
                Some(Subpage::ClockFormat) => {
                    Some(vec![language.t("clock"), language.t("clockFormat")])
                }
                Some(Subpage::TimeFormat) => {
                    Some(vec![language.t("clock"), language.t("timeFormat")])
                }
                Some(Subpage::ClockSize) => {
                    Some(vec![language.t("clock"), language.t("clockSize")])
                }
                Some(Subpage::WeatherLocation | Subpage::Temperature) => Some(vec![
                    language.t("weather"),
                    language.t(if state.subpage == Some(Subpage::WeatherLocation) {
                        "location"
                    } else {
                        "temperature"
                    }),
                ]),
                Some(Subpage::InputIcons(_)) => {
                    Some(vec![language.t("inputs"), language.t("inputIcon")])
                }
                Some(Subpage::Input(id)) => Some(vec![
                    language.t("inputs"),
                    state
                        .inventory
                        .inputs
                        .iter()
                        .find(|input| &input.id == id)
                        .map_or(language.t("inputs"), |input| {
                            state.preferences.input_title(input)
                        }),
                ]),
                _ => None,
            };
            let sub = match &state.subpage {
                Some(Subpage::AppNames) => language.t("appNames"),
                Some(Subpage::Greeting) => language.t("greeting"),
                Some(Subpage::Date) => language.t("date"),
                Some(Subpage::Weather) => language.t("weather"),
                Some(Subpage::Shortcuts) => language.t("shortcuts"),
                Some(Subpage::Inputs) => language.t("inputs"),
                Some(Subpage::Clock) => language.t("clock"),
                Some(Subpage::QuickPanel) => language.t("quickSettings"),
                Some(Subpage::SpotlightRows) => language.t(if state.watchlist_active {
                    "watchlistRows"
                } else {
                    "spotlightRows"
                }),
                Some(Subpage::MusicSource) => language.t("musicSource"),
                Some(Subpage::WallpaperOptions) => language.t("options"),
                Some(Subpage::Language) => language.t("language"),
                Some(Subpage::TextRendering) => language.t("textRendering"),
                Some(Subpage::Collections) => language.t("collections"),
                Some(Subpage::MoveCollection(_)) => language.t("moveToCollection"),
                Some(Subpage::Discover) => language.t("discover"),
                Some(Subpage::AppUpdates) => language.t("appUpdates"),
                _ => "",
            };
            let mut path = vec![label];
            path.extend(nested_path.unwrap_or_else(|| vec![sub]));
            let gap = 6.;
            let chevron_size = 17.;
            let separators_width = (path.len() - 1) as f32 * (gap * 2. + chevron_size);
            let mut style = text(20.8, 550, -0.02);
            let text_width: f32 = path.iter().map(|part| assets.width(part, style)).sum();
            style.size *= ((rect.w - 48.4 - separators_width) / text_width).min(1.);
            let muted = if focused {
                c(0x2c2c2c, 0.7)
            } else {
                c(0xeeeeee, 0.73)
            };
            let mut x = rect.x + 24.2;
            for (position, &part) in path.iter().enumerate() {
                if position > 0 {
                    out.icon(
                        assets,
                        "right",
                        Rect::new(x + gap, rect.y + 27., chevron_size, chevron_size),
                        muted,
                    );
                    x += gap * 2. + chevron_size;
                }
                let width = assets.width(part, style);
                out.text(
                    part,
                    Rect::new(x, rect.y + 23.5, width + 2., 25.),
                    style,
                    if position == path.len() - 1 {
                        color
                    } else {
                        muted
                    },
                    false,
                );
                x += width;
            }
        } else {
            out.text(
                label,
                Rect::new(rect.x + 24.2, rect.y + 23.5, 330., 25.),
                text(20.8, 550, -0.02),
                color,
                false,
            );
            if index == SYSTEM_SECTION && state.updates_badge() {
                let width = assets.width(label, text(20.8, 550, -0.02));
                update_dot(out, (rect.x + 24.2 + width + 12., rect.y + 30.));
            }
            if state.section == index {
                out.icon(
                    assets,
                    "right",
                    Rect::new(rect.x + rect.w - 42.6, rect.y + 26.8, 18.4, 18.4),
                    if focused {
                        c(0x2c2c2c, 0.6)
                    } else {
                        c(0xeeeeee, 0.5)
                    },
                );
            }
        }
        out.control(Target::Sidebar(index), rect, false);
    }
}

fn settings_content(out: &mut Scene, state: &State, assets: &Assets, now: OffsetDateTime) {
    let language = state.preferences.language;
    let s = state.scroll;
    // Background → Options is a list of setting rows, drawn with the sections below.
    if let Some(subpage) = state
        .subpage
        .as_ref()
        .filter(|subpage| **subpage != Subpage::WallpaperOptions)
    {
        let start = out.draw.len();
        if matches!(
            subpage,
            Subpage::WeatherLocation
                | Subpage::Weather
                | Subpage::Shortcuts
                | Subpage::Inputs
                | Subpage::Greeting
                | Subpage::Date
                | Subpage::AppNames
                | Subpage::Clock
                | Subpage::QuickPanel
                | Subpage::Discover
                | Subpage::SpotlightRows
                | Subpage::AppUpdates
        ) {
            match subpage {
                Subpage::Discover => discover_page(out, state, assets),
                Subpage::WeatherLocation => location_settings(out, state, assets),
                Subpage::Weather => weather_settings(out, state, assets),
                Subpage::Shortcuts => shortcut_settings(out, state, assets),
                Subpage::Inputs => inputs_settings(out, state, assets),
                Subpage::Greeting => greeting_settings(out, state, assets),
                Subpage::Date => date_settings(out, state, assets),
                Subpage::AppNames => app_name_settings(out, state, assets),
                Subpage::Clock => clock_settings(out, state, assets),
                Subpage::QuickPanel => quick_panel_settings(out, state, assets),
                Subpage::SpotlightRows => spotlight_rows_settings(out, state, assets),
                Subpage::AppUpdates => app_updates_settings(out, state, assets),
                _ => unreachable!(),
            }
            if let Some(opened) = state.panel_started {
                out.fade(start, (opened.elapsed().as_secs_f32() / 0.15).min(1.), 1.);
            }
            return;
        }
        // Collection rows own their text; the list below borrows it.
        let collection_rows: Vec<(String, String, bool)> = match subpage {
            Subpage::Collections | Subpage::MoveCollection(_) => {
                let current = match subpage {
                    Subpage::MoveCollection(id) => state.wallpaper_collection(id).to_owned(),
                    _ => state.collection.id.clone(),
                };
                let mut rows: Vec<(String, String, bool)> = state
                    .collections()
                    .into_iter()
                    .map(|(id, size)| {
                        let mut parts = vec![if size == 1 {
                            "1 wallpaper".to_string()
                        } else {
                            format!("{size} wallpapers")
                        }];
                        if let Some((start, end)) = crate::collections::holiday_window(
                            &id,
                            time::OffsetDateTime::now_utc().year(),
                        ) {
                            parts.push(format!(
                                "{} {} – {} {}",
                                short_month(start.month()),
                                start.day(),
                                short_month(end.month()),
                                end.day()
                            ));
                        }
                        if let Some(schedule) = state.preferences.collection_schedules.get(&id) {
                            parts.push(schedule.label().into());
                        }
                        if matches!(subpage, Subpage::Collections) && id == state.collection.id {
                            parts.push(match state.collection.reason {
                                crate::collections::Reason::Manual => "Showing now".into(),
                                crate::collections::Reason::Default => "Showing now".into(),
                                crate::collections::Reason::Holiday(end) => format!(
                                    "Showing for the holiday until {} {}",
                                    short_month(end.month()),
                                    end.day()
                                ),
                                crate::collections::Reason::Scheduled(_) => {
                                    "Showing on its schedule".into()
                                }
                            });
                        }
                        if let Some((holiday, end)) = &state.collection.mix
                            && matches!(subpage, Subpage::Collections)
                            && *holiday == id
                        {
                            parts.push(format!(
                                "Mixed in for the holiday until {} {}",
                                short_month(end.month()),
                                end.day()
                            ));
                        }
                        let selected = id == current;
                        (crate::collections::name(&id), parts.join(" · "), selected)
                    })
                    .collect();
                if matches!(subpage, Subpage::Collections) {
                    rows.extend(state.custom_collections().into_iter().map(|id| {
                        let schedule = state.preferences.collection_schedules.get(&id);
                        (
                            format!("{} schedule", crate::collections::name(&id)),
                            schedule.map_or("Only when chosen".into(), |schedule| {
                                format!("Shows on its own: {}", schedule.label())
                            }),
                            false,
                        )
                    }));
                    // Typing on the TV's own keyboard shows the name here as it grows.
                    let typing = state.text_input_active()
                        && state.keyboard_field == TextField::CollectionName;
                    rows.push((
                        if typing {
                            format!(
                                "{}: {}|",
                                language.t("newCollection"),
                                state.collection_name
                            )
                        } else {
                            language.t("newCollection").to_string()
                        },
                        "Name it, then Discover finds photos for it".into(),
                        false,
                    ));
                }
                rows
            }
            Subpage::MusicSource => state
                .music_sources()
                .into_iter()
                .map(|(source, title, description)| {
                    let selected = source.as_ref() == Some(&state.preferences.music_source);
                    (title, description, selected)
                })
                .collect(),
            _ => vec![],
        };
        let options: Vec<(&str, Option<&str>, bool)> = match subpage {
            Subpage::WallpaperOptions => vec![],
            Subpage::Collections | Subpage::MoveCollection(_) | Subpage::MusicSource => {
                collection_rows
                    .iter()
                    .map(|(title, description, selected)| {
                        (title.as_str(), Some(description.as_str()), *selected)
                    })
                    .collect()
            }
            Subpage::DateFormat => crate::model::DateFormat::ALL
                .iter()
                .map(|format| {
                    (
                        format.label(language),
                        None,
                        *format == state.preferences.date_format,
                    )
                })
                .collect(),
            Subpage::ClockFormat => vec![
                (language.t("hour12"), None, !state.preferences.hour_24),
                (language.t("hour24"), None, state.preferences.hour_24),
            ],
            Subpage::TimeFormat => vec![
                ("HH:MM", None, !state.preferences.show_seconds),
                ("HH:MM:SS", None, state.preferences.show_seconds),
            ],
            Subpage::ClockSize => crate::model::ClockSize::ALL
                .iter()
                .map(|size| {
                    (
                        language.t(size.label_key()),
                        None,
                        *size == state.preferences.clock_size,
                    )
                })
                .collect(),
            Subpage::InputIcons(id) => {
                let current = state.preferences.input_icon(id);
                std::iter::once((language.t("inputIconAutomatic"), None, current.is_none()))
                    .chain(
                        crate::model::INPUT_ICONS
                            .iter()
                            .map(|(icon, key)| (language.t(key), None, current == Some(*icon))),
                    )
                    .collect()
            }
            Subpage::Input(id) => {
                let current = state
                    .preferences
                    .input_modes
                    .get(id)
                    .copied()
                    .unwrap_or_default();
                vec![
                    (
                        language.t("stateOn"),
                        Some(language.t("inputAlways")),
                        current == InputMode::On,
                    ),
                    (
                        language.t("stateOff"),
                        Some(language.t("inputNever")),
                        current == InputMode::Off,
                    ),
                    (
                        language.t("stateAuto"),
                        Some(language.t("inputWhenConnected")),
                        current == InputMode::Auto,
                    ),
                ]
            }
            Subpage::Temperature => vec![
                (
                    language.t("celsius"),
                    None,
                    state.preferences.temperature_unit == Unit::Celsius,
                ),
                (
                    language.t("fahrenheit"),
                    None,
                    state.preferences.temperature_unit == Unit::Fahrenheit,
                ),
            ],
            Subpage::WeatherLocation
            | Subpage::Weather
            | Subpage::Shortcuts
            | Subpage::Inputs
            | Subpage::Greeting
            | Subpage::Date
            | Subpage::AppNames
            | Subpage::Clock
            | Subpage::QuickPanel
            | Subpage::Discover
            | Subpage::SpotlightRows
            | Subpage::AppUpdates => {
                unreachable!()
            }
            Subpage::Language => Language::ALL
                .into_iter()
                .map(|option| (option.name(), None, option == language))
                .collect(),
            Subpage::TextRendering => crate::text_rendering::TextRendering::ALL
                .into_iter()
                .map(|mode| {
                    (
                        language.t(mode.label_key()),
                        Some(language.t("textRenderingRestart")),
                        mode == state.preferences.text_rendering,
                    )
                })
                .collect(),
        };
        for (index, (title, description, selected)) in options.into_iter().enumerate() {
            let h = if description.is_some() { 90.7 } else { 72. };
            let icon = if matches!(subpage, Subpage::InputIcons(_)) && index > 0 {
                Some(format!("input-{}", crate::model::INPUT_ICONS[index - 1].0))
            } else {
                None
            };
            row(
                out,
                state,
                assets,
                Row {
                    target: Target::Choice(index),
                    rect: Rect::new(640., 164.8 + index as f32 * (h + 12.) - s, 1120., h),
                    title,
                    icon: icon.as_deref(),
                    value: None,
                    description,
                    selected,
                    chevron: false,
                },
            );
        }
        if let Subpage::Input(id) = subpage {
            input_name_rows(out, state, assets, id, 164.8 + 3. * 102.7 + 16. - s);
        }
        if let Some(opened) = state.panel_started {
            out.fade(start, (opened.elapsed().as_secs_f32() / 0.15).min(1.), 1.);
        }
        return;
    }
    // "Night until 6:54 AM": which half Day and night thinks it is, and when it next switches.
    let day_night_value: &str = &{
        let night = state.is_night(now);
        let next = state.sun_times(now).map(|(rise, set)| {
            let at = |unix: i64| {
                OffsetDateTime::from_unix_timestamp(unix)
                    .map(|at| at.to_offset(now.offset()))
                    .ok()
            };
            if night { at(rise) } else { at(set) }
        });
        let label = language.t(if night { "nightNow" } else { "dayNow" });
        match next.flatten() {
            Some(at) => language.format(
                "untilTime",
                &[
                    ("state", label),
                    (
                        "time",
                        &language.clock(at, state.preferences.hour_24, false),
                    ),
                ],
            ),
            None => label.to_owned(),
        }
    };
    let music_source_value = state.music_source_label();
    let music_level_value = format!("{} %", (state.preferences.music_level * 100.).round());
    let ambient_value = match state.preferences.ambient_minutes {
        0 => language.t("stateOff").to_owned(),
        minutes => language.format("minutesShort", &[("minutes", &minutes.to_string())]),
    };
    let wallpaper_options = state.subpage == Some(Subpage::WallpaperOptions);
    let clock_value = format!(
        "{} · {}",
        language.t(state.preferences.clock_style.label_key()),
        language.t(state.preferences.clock_size.label_key())
    );
    match state.section {
        section
            if wallpaper_options
                || matches!(
                    section,
                    crate::state::HOME_SECTION
                        | crate::state::DRAWER_SECTION
                        | crate::state::AMBIENT_SECTION
                        | crate::state::CONTROLS_SECTION
                        | crate::state::MUSIC_SECTION
                        | WIDGETS_SECTION
                ) =>
        {
            let all = [
                (0, "appNames", "type", None, true),
                (1, "clock", "clock", Some(clock_value.as_str()), true),
                (
                    BACK_RECENTS_ROW,
                    "backRecents",
                    "recent",
                    Some(if state.preferences.back_recents {
                        language.t("stateOn")
                    } else {
                        language.t("stateOff")
                    }),
                    false,
                ),
                (
                    LANDING_ROW,
                    "landingLayout",
                    "eye",
                    Some(if state.preferences.landing_layout {
                        language.t("stateOn")
                    } else {
                        language.t("stateOff")
                    }),
                    false,
                ),
                (
                    TILE_LIFT_ROW,
                    "tileLift",
                    "eye",
                    Some(if state.preferences.tile_lift {
                        language.t("stateOn")
                    } else {
                        language.t("stateOff")
                    }),
                    false,
                ),
                (
                    MUSIC_ROW,
                    "backgroundMusic",
                    "volume",
                    Some(if state.preferences.music {
                        language.t("stateOn")
                    } else {
                        language.t("stateOff")
                    }),
                    false,
                ),
                (
                    crate::state::MUSIC_SOURCE_ROW,
                    "musicSource",
                    "music-note",
                    Some(&music_source_value),
                    true,
                ),
                (
                    crate::state::MUSIC_WHEN_ROW,
                    "musicWhen",
                    "clock",
                    Some(language.t(state.preferences.music_when.label_key())),
                    false,
                ),
                (
                    crate::state::MUSIC_LEVEL_ROW,
                    "musicLevel",
                    "volume",
                    Some(&music_level_value),
                    false,
                ),
                (
                    crate::state::MUSIC_DISPLAY_ROW,
                    "musicDisplay",
                    "music-note",
                    Some(language.t(match state.preferences.music_display {
                        crate::model::MusicDisplay::NowPlaying => "musicNowPlaying",
                        crate::model::MusicDisplay::Note => "musicNoteOnly",
                    })),
                    false,
                ),
                (
                    DIM_OTHERS_ROW,
                    "appTransparency",
                    "eye",
                    Some(language.t(state.preferences.tile_transparency().label_key())),
                    false,
                ),
                (
                    crate::state::TONE_DOWN_ROW,
                    "toneDownTiles",
                    "eye",
                    Some(if state.preferences.tone_down_tiles {
                        language.t("stateOn")
                    } else {
                        language.t("stateOff")
                    }),
                    false,
                ),
                (
                    AMBIENT_ROW,
                    "ambientScreen",
                    "clock",
                    Some(ambient_value.as_str()),
                    false,
                ),
                (
                    GLASS_CLOCK_ROW,
                    "glassClock",
                    "clock",
                    Some(if state.preferences.glass_clock {
                        language.t("stateOn")
                    } else {
                        language.t("stateOff")
                    }),
                    false,
                ),
                (
                    MORE_APPS_ROW,
                    "moreAppsHint",
                    "grid",
                    Some(language.t(state.preferences.more_apps_hint.label_key())),
                    false,
                ),
                (
                    DRAWER_TOOLBAR_ROW,
                    "drawerToolbar",
                    "search",
                    Some(if state.preferences.drawer_toolbar {
                        language.t("stateOn")
                    } else {
                        language.t("stateOff")
                    }),
                    false,
                ),
                (
                    APP_SORTING_ROW,
                    "appSorting",
                    "grid",
                    Some(language.t(state.preferences.app_sorting.label_key())),
                    false,
                ),
                (SPOTLIGHT_ROWS_ROW, "spotlightRows", "eye", None, true),
                (
                    crate::state::WATCHLIST_ROWS_ROW,
                    "watchlistRows",
                    "eye",
                    None,
                    true,
                ),
                (
                    crate::state::SPOTLIGHT_NUVIO_ROW,
                    "spotlightOthers",
                    "grid",
                    Some(if state.preferences.spotlight_nuvio {
                        "Nuvio"
                    } else {
                        "Plex"
                    }),
                    false,
                ),
                (
                    SPOTLIGHT_LAYOUT_ROW,
                    "spotlightLayout",
                    "grid",
                    Some(language.t(if state.preferences.spotlight_showcase {
                        "layoutShowcase"
                    } else {
                        "layoutRows"
                    })),
                    false,
                ),
                (
                    SPOTLIGHT_FIRST_ROW,
                    "spotlightFirst",
                    "grid",
                    Some(if state.preferences.spotlight_first {
                        "Spotlight"
                    } else {
                        language.t("apps")
                    }),
                    false,
                ),
                (
                    SPOTLIGHT_ROW,
                    "spotlightSetting",
                    "sparkles",
                    Some(if state.preferences.spotlight {
                        language.t("stateOn")
                    } else {
                        language.t("stateOff")
                    }),
                    false,
                ),
                (
                    UI_SOUNDS_ROW,
                    "uiSounds",
                    "volume",
                    Some(if !state.preferences.ui_sounds {
                        language.t("stateOff")
                    } else if state.ui_sounds_unavailable {
                        language.t("soundUnavailable")
                    } else if let Some(detail) = &state.ui_sounds_detail {
                        detail.as_str()
                    } else {
                        language.t("stateOn")
                    }),
                    false,
                ),
                (
                    POWER_ON_ROW,
                    "powerOn",
                    "clock",
                    Some(language.t(state.preferences.power_on.label_key())),
                    false,
                ),
                (
                    crate::state::SCREEN_SAVER_ROW,
                    "screenSaverHold",
                    "moonlight",
                    Some(language.t(state.preferences.screen_saver_hold.label_key())),
                    false,
                ),
                (
                    HOLIDAYS_ROW,
                    "holidayMode",
                    "sparkles",
                    Some(language.t(state.preferences.holiday_mode.label_key())),
                    false,
                ),
                (
                    HOLIDAY_REMINDERS_ROW,
                    "holidayReminders",
                    "sparkles",
                    Some(if state.preferences.holiday_reminders {
                        language.t("stateOn")
                    } else {
                        language.t("stateOff")
                    }),
                    false,
                ),
                (
                    WALLPAPER_TINT_ROW,
                    "wallpaperTint",
                    "weather-sun",
                    Some(language.t(state.preferences.wallpaper_tint.label_key())),
                    false,
                ),
                (
                    crate::state::MENU_BACKDROP_ROW,
                    "menuBackdrop",
                    "sparkles",
                    Some(language.t(state.preferences.menu_backdrop.label_key())),
                    false,
                ),
                (
                    UI_SOUND_OUTPUT_ROW,
                    "uiSoundOutput",
                    "volume",
                    Some(
                        state
                            .preferences
                            .ui_sound_output
                            .as_deref()
                            .unwrap_or(language.t("outputDefault")),
                    ),
                    false,
                ),
                (
                    UI_SOUND_LEVEL_ROW,
                    "uiSoundLevel",
                    "volume",
                    Some(language.t(state.preferences.ui_sound_level.label_key())),
                    false,
                ),
                (QUICK_PANEL_ROW, "quickSettings", "gear", None, true),
                (
                    PIXEL_SHIFT_ROW,
                    "pixelShift",
                    "motion",
                    Some(if state.preferences.pixel_shift {
                        language.t("stateOn")
                    } else {
                        language.t("stateOff")
                    }),
                    false,
                ),
                (
                    WEATHER_EFFECTS_ROW,
                    "weatherEffects",
                    "weather-snow",
                    Some(if state.preferences.weather_effects {
                        language.t("stateOn")
                    } else {
                        language.t("stateOff")
                    }),
                    false,
                ),
                (
                    DAY_NIGHT_ROW,
                    "dayNightWallpapers",
                    "weather-moon",
                    Some(if state.preferences.day_night {
                        day_night_value
                    } else {
                        language.t("stateOff")
                    }),
                    false,
                ),
            ];
            let order = if wallpaper_options {
                crate::state::wallpaper_option_rows(&state.preferences)
            } else {
                crate::state::section_rows(state.section, &state.preferences)
            };
            // Background → Options starts with the two buttons that used to sit above the gallery.
            let lead = if wallpaper_options {
                let gradient = language.t(if state.preferences.wallpaper_gradient {
                    state.preferences.gradient_strength.label_key()
                } else {
                    "stateOff"
                });
                let rotation = language.t(if state.preferences.wallpaper_cycle {
                    state.preferences.cycle_interval.label_key()
                } else {
                    "stateOff"
                });
                for (position, (target, key, icon, value)) in [
                    (
                        Target::WallpaperGradient,
                        "wallpaperGradient",
                        if state.preferences.wallpaper_gradient {
                            "eye"
                        } else {
                            "eye-off"
                        },
                        gradient,
                    ),
                    (
                        Target::WallpaperCycle,
                        "wallpaperCycle",
                        if state.preferences.wallpaper_cycle {
                            "refresh"
                        } else {
                            "refresh-off"
                        },
                        rotation,
                    ),
                ]
                .into_iter()
                .enumerate()
                {
                    row(
                        out,
                        state,
                        assets,
                        Row {
                            target,
                            rect: Rect::new(640., 164.8 + position as f32 * 84. - s, 1120., 72.),
                            title: language.t(key),
                            icon: Some(icon),
                            value: Some(value),
                            description: None,
                            selected: false,
                            chevron: false,
                        },
                    );
                }
                2
            } else {
                0
            };
            let shown = order
                .iter()
                .filter(|wanted| all.iter().any(|row| row.0 == **wanted))
                .count();
            for (position, (index, key, icon, value, chevron)) in order
                .iter()
                .filter_map(|wanted| all.iter().find(|row| row.0 == *wanted).cloned())
                .enumerate()
            {
                let position = position + lead;
                row(
                    out,
                    state,
                    assets,
                    Row {
                        target: Target::Setting(index),
                        rect: Rect::new(640., 164.8 + position as f32 * 84. - s, 1120., 72.),
                        title: language.t(key),
                        icon: Some(icon),
                        value,
                        description: None,
                        selected: false,
                        chevron,
                    },
                );
            }
            if section == WIDGETS_SECTION && !wallpaper_options {
                let on_off = |on: bool| language.t(if on { "stateOn" } else { "stateOff" });
                let greeting_value = if state.preferences.show_greeting
                    && !state.preferences.greeting_name.trim().is_empty()
                {
                    state.preferences.greeting_name.trim()
                } else {
                    on_off(state.preferences.show_greeting)
                };
                let weather_value = match &state.preferences.weather_location {
                    Some(place) if state.preferences.show_weather => place.name.as_str(),
                    _ => on_off(state.preferences.show_weather),
                };
                for (index, (widget, key, icon, value)) in [
                    (
                        4,
                        "date",
                        "clock",
                        Some(on_off(state.preferences.show_date)),
                    ),
                    (0, "greeting", "type", Some(greeting_value)),
                    (1, "weather", "weather-sun", Some(weather_value)),
                    (2, "shortcuts", "sparkles", None),
                    (3, "inputs", "input-hdmi", None),
                ]
                .into_iter()
                .enumerate()
                {
                    let position = index + shown;
                    row(
                        out,
                        state,
                        assets,
                        Row {
                            target: Target::Widget(widget),
                            rect: Rect::new(640., 164.8 + position as f32 * 84. - s, 1120., 72.),
                            title: language.t(key),
                            icon: Some(icon),
                            value,
                            description: None,
                            selected: false,
                            chevron: true,
                        },
                    );
                }
            }
        }
        1 => {
            let actions_start = out.draw.len();
            let upload_label = language.t("uploadWallpaper");
            let upload_width = (assets.width(upload_label, text(20.8, 550, -0.02)) + 88.)
                .ceil()
                .min(520.);
            let options_label = language.t("options");
            let options_width = (assets.width(options_label, text(20.8, 550, -0.02)) + 120.)
                .ceil()
                .min(360.);
            row(
                out,
                state,
                assets,
                Row {
                    target: Target::WallpaperOptions,
                    rect: Rect::new(1760. - options_width, 164.8, options_width, 64.),
                    title: options_label,
                    icon: Some("settings"),
                    value: None,
                    description: None,
                    selected: false,
                    chevron: true,
                },
            );
            row(
                out,
                state,
                assets,
                Row {
                    target: Target::UploadWallpaper,
                    rect: Rect::new(
                        1760. - options_width - 20. - upload_width,
                        164.8,
                        upload_width,
                        64.,
                    ),
                    title: upload_label,
                    icon: Some("upload"),
                    value: None,
                    description: None,
                    selected: false,
                    chevron: false,
                },
            );
            // The collection the gallery lists, at the left above the first column.
            let collection_name = crate::collections::name(state.gallery_collection());
            let discover_label = language.t("discover");
            let discover_width = if state.unsplash_ready {
                (assets.width(discover_label, text(20.8, 550, -0.02)) + 88.)
                    .ceil()
                    .min(260.)
            } else {
                0.
            };
            let collection_room = 1760.
                - options_width
                - 40.
                - upload_width
                - 640.
                - if state.unsplash_ready {
                    discover_width + 20.
                } else {
                    0.
                };
            let collection_width = (assets.width(&collection_name, text(20.8, 550, -0.02)) + 156.)
                .ceil()
                .clamp(180., collection_room.max(180.));
            row(
                out,
                state,
                assets,
                Row {
                    target: Target::WallpaperCollection,
                    rect: Rect::new(640., 164.8, collection_width, 64.),
                    title: &collection_name,
                    icon: Some("grid"),
                    value: None,
                    description: None,
                    selected: false,
                    chevron: true,
                },
            );
            if state.unsplash_ready {
                row(
                    out,
                    state,
                    assets,
                    Row {
                        target: Target::DiscoverOpen,
                        rect: Rect::new(640. + collection_width + 20., 164.8, discover_width, 64.),
                        title: discover_label,
                        icon: Some("search"),
                        value: None,
                        description: None,
                        selected: false,
                        chevron: false,
                    },
                );
            }
            // Fixed actions sit above the gallery, without cutting off scrolling cards.
            let actions = out.draw.split_off(actions_start);
            if state.background_count() == 0 {
                let hint = if state.unsplash_ready {
                    format!(
                        "No wallpapers in {collection_name} yet. Discover finds photos for it, or upload from your phone."
                    )
                } else {
                    format!("No wallpapers in {collection_name} yet. Upload some from your phone.")
                };
                out.text(
                    &hint,
                    Rect::new(640., 262.8, 1120., 30.),
                    text(19.2, 500, 0.),
                    c(0xffffff, 0.72),
                    false,
                );
                if state.removable_collection().is_some() {
                    let label = format!("Remove {collection_name}");
                    let width = (assets.width(&label, text(20.8, 550, -0.02)) + 156.)
                        .ceil()
                        .min(560.);
                    row(
                        out,
                        state,
                        assets,
                        Row {
                            target: Target::RemoveCollection,
                            rect: Rect::new(640., 316.8, width, 64.),
                            title: &label,
                            icon: Some("close"),
                            value: None,
                            description: None,
                            selected: false,
                            chevron: false,
                        },
                    );
                }
            }
            for index in 0..state.background_count() {
                let id = state.background_id(index).unwrap();
                let custom = state.wallpapers.iter().find(|item| item.id == id);
                let rect = Rect::new(
                    640. + (index % 3) as f32 * 380.,
                    252.8 + (index / 3) as f32 * 226.5 - s,
                    360.,
                    202.5,
                );
                out.shadow(rect, 16., 15., 3., 0.13);
                out.image(
                    custom.map_or_else(
                        || assets.path(format!("thumbnails/{id}.jpg")),
                        |item| item.thumbnail(),
                    ),
                    rect,
                    16.,
                    false,
                );
                out.border(rect, 16., 1., c(0xffffff, 0.086));
                if state.preferences.background == id {
                    out.border(rect.inset(-2.), 18., 2., c(0xdedede, 1.));
                    out.border(rect.inset(-7.), 23., 3., c(0xdedede, 0.10));
                    let check = Rect::new(rect.x + rect.w - 28., rect.y + rect.h - 28., 21.6, 21.6);
                    out.shape(check, 10.8, c(0xf3f3f3, 1.));
                    out.icon(assets, "check", check.inset(3.6), c(0x333333, 1.));
                }
                // A small moon marks wallpapers kept for night.
                if state
                    .preferences
                    .night_wallpapers
                    .iter()
                    .any(|item| item == id)
                {
                    let badge = Rect::new(rect.x + 12., rect.y + 12., 34., 34.);
                    out.shape(badge, 17., c(0x101520, 0.72));
                    out.icon(assets, "weather-moon", badge.inset(8.), c(0xffffff, 0.92));
                }
                if state.focus == Target::Background(index) {
                    out.ring(rect, 16.);
                }
                out.control(Target::Background(index), rect, true);
            }
            out.draw.extend(actions);
        }
        SYSTEM_SECTION => {
            let rect = Rect::new(640., 164.8 - s, 1120., 220.);
            let title = if matches!(state.update, crate::update::InstallStatus::Failed(_)) {
                "updateError"
            } else if state.available_update.is_some() {
                "updateAvailable"
            } else {
                match state.update_status {
                    crate::update::Status::Unchecked => "checkForUpdates",
                    crate::update::Status::Checking => "checkingUpdates",
                    crate::update::Status::Checked => "latestVersionInstalled",
                    crate::update::Status::Failed => "updateCheckFailed",
                }
            };
            settings_surface(out, rect, 20.);
            out.text(
                language.t(title),
                Rect::new(rect.x + 24.2, rect.y + 24., rect.w - 48.4, 34.),
                text(24., 550, -0.02).leading(1.4),
                WHITE,
                false,
            );
            out.text(
                if state.clock_wrong {
                    // B219: the quiet note lives here, where a wrong clock shows (checks fail).
                    language.t("clockLooksWrong").to_owned()
                } else if let Some(latest) = &state.available_update {
                    language.format(
                        "updateVersions",
                        &[("current", assets.version.trim()), ("latest", latest)],
                    )
                } else {
                    format!(
                        "{} · {}",
                        language.format("currentVersion", &[("current", assets.version.trim())]),
                        language.t("basedOnLuma")
                    )
                },
                Rect::new(rect.x + 24.2, rect.y + 74., rect.w - 48.4, 32.),
                text(20.8, 450, -0.02).leading(1.4),
                c(0xeeeeee, 0.73),
                false,
            );
            row(
                out,
                state,
                assets,
                Row {
                    target: if state.available_update.is_some() {
                        Target::InstallUpdate
                    } else {
                        Target::CheckUpdates
                    },
                    rect: Rect::new(rect.x + 24., rect.y + 132., rect.w - 48., 64.),
                    title: &update_value(state),
                    icon: Some(if state.available_update.is_some() {
                        "arrow"
                    } else {
                        "refresh"
                    }),
                    value: None,
                    description: None,
                    selected: false,
                    chevron: false,
                },
            );
            // App updates leads the list when an app Lume looks after is installed; managing
            // apps from a phone follows it.
            let app_updates = (!state.watched_apps().is_empty()).then(|| app_updates_value(state));
            let breaks: &[usize] = if app_updates.is_some() {
                &[2, 5, 7]
            } else {
                &[1, 4, 6]
            };
            for (position, (index, title, icon, value, chevron)) in app_updates
                .as_ref()
                .map(|value| {
                    (
                        APP_UPDATES_ROW,
                        language.t("appUpdates"),
                        "grid",
                        value.as_deref(),
                        true,
                    )
                })
                .into_iter()
                .chain([
                    (
                        APP_MANAGER_ROW,
                        language.t("manageApps"),
                        "upload",
                        None,
                        true,
                    ),
                    (
                        4,
                        language.t("language"),
                        "language",
                        Some(language.name()),
                        true,
                    ),
                    (
                        2,
                        language.t("reducedMotion"),
                        "motion",
                        Some(if state.preferences.reduced_motion {
                            language.t("stateOn")
                        } else {
                            language.t("stateOff")
                        }),
                        false,
                    ),
                    (
                        7,
                        language.t("textRendering"),
                        "type",
                        Some(language.t(state.preferences.text_rendering.label_key())),
                        true,
                    ),
                    (
                        3,
                        language.t(if state.loading {
                            "refreshNotice"
                        } else {
                            "refreshApps"
                        }),
                        "refresh",
                        None,
                        false,
                    ),
                    (9, language.t("resetIconCache"), "refresh", None, false),
                    (5, language.t("quitApp"), "power", None, false),
                ])
                .enumerate()
            {
                row(
                    out,
                    state,
                    assets,
                    Row {
                        target: Target::Setting(index),
                        rect: Rect::new(
                            640.,
                            408.8
                                + position as f32 * 84.
                                + breaks.iter().filter(|&&at| position >= at).count() as f32 * 16.
                                - s,
                            1120.,
                            72.,
                        ),
                        title,
                        icon: Some(icon),
                        value,
                        description: None,
                        selected: false,
                        chevron,
                    },
                );
            }
        }
        _ => {}
    }
}

fn inputs_settings(out: &mut Scene, state: &State, assets: &Assets) {
    let language = state.preferences.language;
    let s = state.scroll;
    for (index, input) in state.inventory.inputs.iter().enumerate() {
        let mode = state
            .preferences
            .input_modes
            .get(&input.id)
            .copied()
            .unwrap_or_default();
        row(
            out,
            state,
            assets,
            Row {
                target: Target::InputMode(input.id.clone()),
                rect: Rect::new(640., 164.8 + index as f32 * 102.7 - s, 1120., 90.7),
                title: state.preferences.input_title(input),
                icon: Some(&format!(
                    "input-{}",
                    state.preferences.input_icon_shown(input)
                )),
                value: Some(language.t(match mode {
                    InputMode::On => "stateOn",
                    InputMode::Off => "stateOff",
                    InputMode::Auto => "stateAuto",
                })),
                description: Some(&input_status(
                    input,
                    state.preferences.input_title(input),
                    language,
                )),
                selected: false,
                chevron: true,
            },
        );
    }
    let mut y = 164.8 + state.inventory.inputs.len() as f32 * 102.7 + 16. - s;
    if state.inventory.inputs.is_empty() {
        out.text(
            language.t("noInputs"),
            Rect::new(664., 165. - s, 1000., 26.),
            text(16.8, 400, 0.).leading(1.5),
            c(0xf5f5f5, 0.72),
            false,
        );
        y += 36.;
    }
    row(
        out,
        state,
        assets,
        Row {
            target: Target::Setting(3),
            rect: Rect::new(640., y, 1120., 72.),
            title: if state.loading {
                language.t("refreshNotice")
            } else {
                language.t("refreshInputs")
            },
            icon: Some("refresh"),
            value: None,
            description: None,
            selected: false,
            chevron: false,
        },
    );
    row(
        out,
        state,
        assets,
        Row {
            target: Target::InputsMenu,
            rect: Rect::new(640., y + 84., 1120., 72.),
            title: language.t("inputsMenu"),
            icon: Some("input-hdmi"),
            value: Some(if state.preferences.inputs_menu {
                language.t("stateOn")
            } else {
                language.t("stateOff")
            }),
            description: None,
            selected: false,
            chevron: false,
        },
    );
}

fn greeting_settings(out: &mut Scene, state: &State, assets: &Assets) {
    let language = state.preferences.language;
    let description = if state.text_input_active() && state.keyboard_field == TextField::Name {
        format!("{}|", state.greeting_name_draft)
    } else if state.preferences.greeting_name.is_empty() {
        language.t("stateOff").into()
    } else {
        state.preferences.greeting_name.clone()
    };
    row(
        out,
        state,
        assets,
        Row {
            target: Target::GreetingName,
            rect: Rect::new(640., 248.8 - state.scroll, 1120., 90.7),
            title: language.t("name"),
            icon: Some("type"),
            value: None,
            description: Some(&description),
            selected: false,
            chevron: true,
        },
    );
    // Always present so completing name entry cannot move a clicked control.
    row(
        out,
        state,
        assets,
        Row {
            target: Target::GreetingNameClear,
            rect: Rect::new(640., 351.5 - state.scroll, 1120., 72.),
            title: language.t("clearName"),
            icon: Some("refresh"),
            value: None,
            description: None,
            selected: false,
            chevron: false,
        },
    );
    row(
        out,
        state,
        assets,
        Row {
            target: Target::GreetingToggle,
            rect: Rect::new(640., 164.8 - state.scroll, 1120., 72.),
            title: language.t("showWidget"),
            icon: None,
            value: Some(language.t(if state.preferences.show_greeting {
                "stateOn"
            } else {
                "stateOff"
            })),
            description: None,
            selected: false,
            chevron: false,
        },
    );
}

fn date_settings(out: &mut Scene, state: &State, assets: &Assets) {
    let language = state.preferences.language;
    for (index, (target, title, value, chevron)) in [
        (
            Target::DateToggle,
            "showWidget",
            language.t(if state.preferences.show_date {
                "stateOn"
            } else {
                "stateOff"
            }),
            false,
        ),
        (
            Target::DateFormat,
            "dateFormat",
            state.preferences.date_format.label(language),
            true,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        row(
            out,
            state,
            assets,
            Row {
                target,
                rect: Rect::new(640., 164.8 + index as f32 * 84. - state.scroll, 1120., 72.),
                title: language.t(title),
                icon: None,
                value: Some(value),
                description: None,
                selected: false,
                chevron,
            },
        );
    }
}

/// Settings → General → Quick settings: switch each panel button on or off.
/// Spotlight's row chooser: every row Plex offers, each on or off, in the user's order. The row
/// being moved shows arrows in place of its state.
fn spotlight_rows_settings(out: &mut Scene, state: &State, assets: &Assets) {
    let language = state.preferences.language;
    let rows = state.spotlight_arrangement();
    let top = 164.8 - state.scroll;
    out.text(
        language.t(if rows.is_empty() {
            "spotlightRowsEmpty"
        } else {
            "spotlightRowsHint"
        }),
        Rect::new(640., top, 1120., 30.),
        text(19.2, 500, 0.),
        c(0xffffff, 0.6),
        false,
    );
    for (index, (id, title)) in rows.iter().enumerate() {
        let hidden = !state.row_shown(id);
        let moving = state.spotlight.moving == Some(index);
        row(
            out,
            state,
            assets,
            Row {
                target: Target::SpotlightRowItem(index),
                rect: Rect::new(640., top + 52. + index as f32 * 84., 1120., 72.),
                title,
                icon: Some(if hidden { "eye-off" } else { "eye" }),
                value: Some(if moving {
                    language.t("spotlightRowMoving")
                } else if hidden {
                    language.t("stateOff")
                } else {
                    language.t("stateOn")
                }),
                description: None,
                selected: moving,
                chevron: false,
            },
        );
    }
}

fn quick_panel_settings(out: &mut Scene, state: &State, assets: &Assets) {
    let language = state.preferences.language;
    for (index, key) in crate::model::QuickKey::ALL.into_iter().enumerate() {
        row(
            out,
            state,
            assets,
            Row {
                target: Target::QuickToggle(key),
                rect: Rect::new(640., 164.8 + index as f32 * 84. - state.scroll, 1120., 72.),
                title: language.t(key.label_key()),
                icon: Some(key.icon()),
                value: Some(if state.preferences.quick_shown(key) {
                    language.t("stateOn")
                } else {
                    language.t("stateOff")
                }),
                description: None,
                selected: false,
                chevron: false,
            },
        );
    }
}

fn clock_settings(out: &mut Scene, state: &State, assets: &Assets) {
    let language = state.preferences.language;
    for (index, (target, key, value)) in [
        (
            Target::ClockFormat,
            "clockFormat",
            language.t(if state.preferences.hour_24 {
                "hour24"
            } else {
                "hour12"
            }),
        ),
        (
            Target::ClockTimeFormat,
            "timeFormat",
            if state.preferences.show_seconds {
                "HH:MM:SS"
            } else {
                "HH:MM"
            },
        ),
        (
            Target::ClockSize,
            "clockSize",
            language.t(state.preferences.clock_size.label_key()),
        ),
        (
            Target::ClockPosition,
            "clockPosition",
            language.t(state.preferences.clock_position.label_key()),
        ),
        (
            Target::ClockStyle,
            "clockStyle",
            language.t(state.preferences.clock_style.label_key()),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        row(
            out,
            state,
            assets,
            Row {
                target,
                rect: Rect::new(640., 164.8 + index as f32 * 84. - state.scroll, 1120., 72.),
                title: language.t(key),
                icon: None,
                value: Some(value),
                description: None,
                selected: false,
                chevron: true,
            },
        );
    }
}

fn app_name_settings(out: &mut Scene, state: &State, assets: &Assets) {
    let language = state.preferences.language;
    for (index, (target, title, enabled)) in [
        (
            Target::AppNamesHome,
            "showOnHome",
            state.preferences.show_home_names,
        ),
        (
            Target::AppNamesApps,
            "showOnApps",
            state.preferences.show_app_names,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        row(
            out,
            state,
            assets,
            Row {
                target,
                rect: Rect::new(640., 164.8 + index as f32 * 84. - state.scroll, 1120., 72.),
                title: language.t(title),
                icon: None,
                value: Some(language.t(if enabled { "stateOn" } else { "stateOff" })),
                description: None,
                selected: false,
                chevron: false,
            },
        );
    }
}

fn input_name_rows(out: &mut Scene, state: &State, assets: &Assets, id: &str, y: f32) {
    let language = state.preferences.language;
    let custom = state.preferences.input_names.get(id);
    let editing = state.text_input_active() && state.keyboard_field == TextField::InputName;
    let description = if editing {
        format!("{}|", state.input_name)
    } else {
        custom
            .cloned()
            .unwrap_or_else(|| language.t("inputNameHint").into())
    };
    row(
        out,
        state,
        assets,
        Row {
            target: Target::InputRename,
            rect: Rect::new(640., y, 1120., 90.7),
            title: language.t("renameInput"),
            icon: Some("type"),
            value: None,
            description: Some(&description),
            selected: false,
            chevron: false,
        },
    );
    if custom.is_some() {
        row(
            out,
            state,
            assets,
            Row {
                target: Target::InputNameReset,
                rect: Rect::new(640., y + 102.7, 1120., 72.),
                title: language.t("clearName"),
                icon: Some("refresh"),
                value: None,
                description: None,
                selected: false,
                chevron: false,
            },
        );
    }
    let icon = state.preferences.input_icon(id);
    let label = icon
        .and_then(|icon| {
            crate::model::INPUT_ICONS
                .iter()
                .find(|(known, _)| *known == icon)
        })
        .map_or("inputIconAutomatic", |(_, key)| *key);
    let preview = icon
        .or_else(|| {
            state
                .inventory
                .inputs
                .iter()
                .find(|input| input.id == id)
                .map(|input| detected_input_icon(input, state.preferences.input_name(input)))
        })
        .unwrap_or("hdmi");
    row(
        out,
        state,
        assets,
        Row {
            target: Target::InputIcon,
            rect: Rect::new(
                640.,
                y + if custom.is_some() { 186.7 } else { 102.7 },
                1120.,
                72.,
            ),
            title: language.t("inputIcon"),
            icon: Some(&format!("input-{preview}")),
            value: Some(language.t(label)),
            description: None,
            selected: false,
            chevron: true,
        },
    );
    if state.preferences.inputs_menu {
        row(
            out,
            state,
            assets,
            Row {
                target: Target::InputInMenu,
                rect: Rect::new(
                    640.,
                    y + 186.7 + if custom.is_some() { 84. } else { 0. },
                    1120.,
                    72.,
                ),
                title: language.t("showInInputsMenu"),
                icon: Some("input-hdmi"),
                value: Some(
                    if state
                        .preferences
                        .inputs_menu_hidden
                        .iter()
                        .any(|item| item == id)
                    {
                        language.t("stateOff")
                    } else {
                        language.t("stateOn")
                    },
                ),
                description: None,
                selected: false,
                chevron: false,
            },
        );
    }
}

fn settings_surface(out: &mut Scene, rect: Rect, radius: f32) {
    out.shape(rect, radius, c(0x171c20, 0.72));
    out.border(rect, radius, 1., c(0xffffff, 0.07));
}

fn shortcut_settings(out: &mut Scene, state: &State, assets: &Assets) {
    let language = state.preferences.language;
    let tiles = &state.preferences.custom_tiles;
    for (index, tile) in tiles.iter().enumerate() {
        let description = format!("{} · {}", tile.method.label(), shorten(&tile.url));
        let y = 248.8 + index as f32 * 102.7 - state.scroll;
        row(
            out,
            state,
            assets,
            Row {
                target: Target::Tile(tile.id.clone()),
                rect: Rect::new(640., y, 1120., 90.7),
                title: &tile.title,
                icon: Some(tile.icon()),
                value: None,
                description: Some(&description),
                selected: false,
                chevron: false,
            },
        );
    }
    if tiles.is_empty() {
        let rect = Rect::new(640., 248.8 - state.scroll, 1120., 220.);
        settings_surface(out, rect, 20.);
        out.icon(
            assets,
            "sparkles",
            Rect::new(rect.x + (rect.w - 32.) / 2., rect.y + 28., 32., 32.),
            c(0xeeeeee, 0.73),
        );
        out.text(
            language.t("noTiles"),
            Rect::new(rect.x + 32., rect.y + 80., rect.w - 64., 34.),
            text(24., 550, -0.02).leading(1.4),
            WHITE,
            true,
        );
        out.text(
            language.t("addFirstShortcutHint"),
            Rect::new(rect.x + 80., rect.y + 130., rect.w - 160., 56.),
            text(18.4, 400, 0.).leading(1.5),
            c(0xf5f5f5, 0.73),
            true,
        );
    }
    row(
        out,
        state,
        assets,
        Row {
            target: Target::TileEditor,
            rect: Rect::new(640., 164.8 - state.scroll, 1120., 72.),
            title: language.t("configure"),
            icon: Some("settings"),
            value: None,
            description: None,
            selected: false,
            chevron: false,
        },
    );
}

/// URLs have no break opportunities, so long ones are cut to a single line.
fn shorten(text: &str) -> String {
    const MAX: usize = 96;
    let count = text.chars().count();
    if count <= MAX {
        text.into()
    } else {
        format!("{}…", text.chars().take(MAX - 1).collect::<String>())
    }
}

/// Status dot colour: green connected, amber when a connected input reports no signal,
/// gray when nothing is plugged in or the TV doesn't say (from upstream 3.2.1).
fn input_status_color(input: &Input) -> u32 {
    match (input.connected, input.signal) {
        (Some(true), Some(false)) => 0xf5b84b,
        (Some(true), _) => 0x60e6a0,
        _ => 0x8c949c,
    }
}

/// Detail under an input's `title`: the TV's own label (when connected, and neither
/// the port nor the title), the port when the title replaces it, then the status.
pub fn input_status(input: &Input, title: &str, language: Language) -> String {
    let mut parts = vec![];
    if input.connected == Some(true) && input.title != input.port && input.title != title {
        parts.push(input.title.as_str());
    }
    if title != input.port {
        parts.push(input.port.as_str());
    }
    parts.push(match input.connected {
        Some(false) => language.t("noDevice"),
        None => language.t("externalInput"),
        Some(true) if input.signal == Some(false) => language.t("noSignal"),
        Some(true) => language.t("connected"),
    });
    parts.join(" · ")
}

struct EmptyState<'a> {
    rect: Rect,
    icon: &'a str,
    title: &'a str,
    hint: &'a str,
    action: Option<Target>,
}
fn empty(out: &mut Scene, state: &State, assets: &Assets, content: EmptyState<'_>) {
    let EmptyState {
        rect,
        icon,
        title,
        hint,
        action,
    } = content;
    out.shape(rect, 17.6, c(0xffffff, 0.02));
    out.border(rect, 17.6, 1., c(0xffffff, 0.05));
    let center = rect.x + rect.w / 2.;
    let top = rect.y
        + if action.is_some() {
            33.
        } else {
            (rect.h - 123.2) / 2.
        };
    out.icon(
        assets,
        icon,
        Rect::new(center - 17.6, top, 35.2, 35.2),
        c(0xd8d8d8, 0.60),
    );
    out.text(
        title,
        Rect::new(rect.x + 32., top + 52., rect.w - 64., 31.),
        text(24., 550, -0.035),
        WHITE,
        true,
    );
    out.text(
        hint,
        Rect::new(center - 352., top + 97.6, 704., 64.),
        text(16., 400, 0.).leading(1.6),
        c(0xf5f5f5, 0.72),
        true,
    );
    if let Some(target) = action {
        let label = state.preferences.language.t(if target == Target::Retry {
            "retry"
        } else {
            "exploreApps"
        });
        let width = assets.width(label, text(15.2, 600, 0.)) + 72.;
        let button = Rect::new(center - width / 2., top + 144.8, width, 46.8);
        out.shape(button, 11.2, c(0xededed, 1.));
        if state.focus == target {
            out.border(button.inset(-7.), 18.2, 2., WHITE);
        }
        out.text(
            label,
            Rect::new(button.x + 20.8, button.y + 14.4, button.w - 72., 18.4),
            text(15.2, 600, 0.),
            c(0x242424, 1.),
            false,
        );
        out.icon(
            assets,
            "arrow",
            Rect::new(button.x + button.w - 38.4, button.y + 14.6, 17.6, 17.6),
            c(0x242424, 1.),
        );
        out.control(target, button, true);
    }
}

fn options(out: &mut Scene, state: &State, assets: &Assets, id: &str, anchor: Option<Rect>) {
    let language = state.preferences.language;
    let shortcut = matches!(
        &state.overlay,
        Some(Overlay::Options {
            restore: Target::Tile(_),
            ..
        })
    );
    let background = matches!(state.overlay, Some(Overlay::BackgroundOptions { .. }));
    let app = state.inventory.apps.iter().find(|app| app.id == id);
    let favorite = state
        .preferences
        .favorites(&state.inventory.apps)
        .iter()
        .any(|item| item == id);
    let deletable = if background {
        state.can_delete_background(id) && state.deleting_wallpaper.is_none()
    } else {
        crate::platform::can_uninstall(id)
    };
    let renamed = state.preferences.app_name(id).is_some();
    // An app's rows: Open, Restart app (where it can be), Rename (and Clear name), the favourite
    // and hide toggles, Delete.
    let app_rows = 4
        + usize::from(crate::platform::can_restart(id))
        + usize::from(renamed)
        + usize::from(deletable);
    let height = if shortcut {
        176.
    } else if background {
        if deletable { 329.6 } else { 252.8 }
    } else {
        22.4 + app_rows as f32 * 76.8
    };
    let card = anchor.unwrap_or(Rect::new(460., 380., 256., 153.6));
    let x = if card.x + card.w + 32. + 520. <= 1836. {
        card.x + card.w + 32.
    } else {
        (card.x - 552.).max(84.)
    };
    let panel = Rect::new(x, card.y.clamp(164., 974. - height), 520., height);
    // Lift the selected card out of the dimmed grid without moving its hit region.
    if background {
        let path = state
            .wallpapers
            .iter()
            .find(|item| item.id == id)
            .map_or_else(
                || assets.path(format!("thumbnails/{id}.jpg")),
                |item| item.thumbnail(),
            );
        out.image(path, card, 16., false);
        out.border(card, 16., 1., c(0xffffff, 0.086));
    } else if let Some(app) = app.filter(|_| !shortcut) {
        let favorite_color = app_face(
            out,
            assets,
            app,
            state.preferences.app_title(app),
            card,
            language,
            19.2,
        );
        if favorite {
            favorite_badge(out, assets, card, favorite_color);
        }
    }
    let panel_start = out.draw.len();
    out.modal = Some(panel);
    out.shadow(panel, 27.2, 120., 25., 0.47);
    out.draw.push(Draw::RoundedGradient(
        panel,
        27.2,
        c(0x34383b, 0.96),
        c(0x24282d, 0.988),
    ));
    out.border(panel, 27.2, 1., c(0xffffff, 0.12));
    let hidden = state.preferences.hidden.iter().any(|item| item == id);
    let actions = if shortcut {
        vec![
            (Target::TileTest(id.into()), language.t("testShortcut")),
            (Target::TileRemove(id.into()), language.t("removeTile")),
        ]
    } else if background {
        let night = state
            .preferences
            .night_wallpapers
            .iter()
            .any(|item| item == id);
        let mut actions = vec![
            (Target::UseBackground, language.t("useBackground")),
            (
                Target::NightBackground,
                language.t(if night { "useInDaytime" } else { "useAtNight" }),
            ),
            (Target::MoveBackground, language.t("moveToCollection")),
        ];
        if deletable {
            actions.push((Target::DeleteBackground, language.t("deleteBackground")));
        }
        actions
    } else {
        let mut actions = vec![(Target::OpenApp, language.t("open"))];
        if crate::platform::can_restart(id) {
            actions.push((Target::RestartApp, language.t("restartApp")));
        }
        actions.push((Target::RenameApp, language.t("renameInput")));
        if renamed {
            actions.push((Target::AppNameReset, language.t("clearName")));
        }
        actions.push((
            Target::Option(0),
            if favorite {
                language.t("removeFavorite")
            } else {
                language.t("addFavorite")
            },
        ));
        actions.push((
            Target::Option(1),
            language.t(if hidden { "showApp" } else { "hideApp" }),
        ));
        if deletable {
            actions.push((Target::Option(2), language.t("deleteApp")));
        }
        actions
    };
    for (row, (target, label)) in actions.into_iter().enumerate() {
        let rect = Rect::new(
            panel.x + 16.,
            panel.y + 16. + row as f32 * 76.8,
            panel.w - 32.,
            67.2,
        );
        let focused = state.focus == target;
        let destructive = matches!(
            target,
            Target::Option(2) | Target::DeleteBackground | Target::TileRemove(_)
        );
        let label_style = text(20.8, 600, -0.02);
        let label_height = label_style.size * label_style.line_height;
        let label_color = if destructive || !focused {
            WHITE
        } else {
            c(0x242424, 1.)
        };
        out.shape(
            rect,
            12.,
            if destructive {
                c(0xd63b35, if focused { 1. } else { 0.25 })
            } else {
                c(0xffffff, if focused { 0.96 } else { 0.10 })
            },
        );
        out.text(
            label,
            Rect::new(
                rect.x + 24.,
                rect.y + (rect.h - label_height) / 2.,
                rect.w - 88.,
                label_height,
            ),
            label_style,
            label_color,
            false,
        );
        out.icon(
            assets,
            match &target {
                Target::OpenApp | Target::TileTest(_) => "arrow",
                Target::RestartApp | Target::AppNameReset => "refresh",
                Target::RenameApp => "type",
                Target::UseBackground => "check",
                Target::Option(0) => {
                    if favorite {
                        "heart-filled"
                    } else {
                        "heart"
                    }
                }
                Target::Option(1) => {
                    if hidden {
                        "eye"
                    } else {
                        "eye-off"
                    }
                }
                _ => "circle-minus",
            },
            Rect::new(rect.x + rect.w - 45.6, rect.y + 22.8, 21.6, 21.6),
            label_color,
        );
        out.control(target, rect, false);
    }
    if let Some(opened) = state.panel_started {
        out.fade(
            panel_start,
            (opened.elapsed().as_secs_f32() / 0.12).min(1.),
            1.,
        );
    }
}

/// The Seerr panel: the title, what Seerr knows of it, and what can be requested.
fn seerr_panel(out: &mut Scene, state: &State, assets: &Assets) {
    use crate::state::{SeerrAction, SeerrPhase};
    let Some(panel_state) = &state.seerr else {
        return;
    };
    let language = state.preferences.language;
    let status = match &panel_state.phase {
        SeerrPhase::Owned => language.t("seerrOwned").to_owned(),
        SeerrPhase::Checking => language.t("seerrChecking").to_owned(),
        SeerrPhase::Ready(info) => language
            .t(match info.status {
                crate::seerr::Status::New => "seerrNew",
                crate::seerr::Status::Requested => "seerrRequested",
                crate::seerr::Status::Failed => "seerrFailed",
                crate::seerr::Status::Partly => "seerrPartly",
                crate::seerr::Status::Available => "seerrAvailable",
            })
            .to_owned(),
        SeerrPhase::Sending => language.t("seerrSending").to_owned(),
        SeerrPhase::Sent(message) | SeerrPhase::Failed(message) => message.clone(),
    };
    let actions = state.seerr_actions();
    let title_style = text(25.6, 700, -0.02);
    let body_style = text(19.2, 500, -0.01).leading(1.45);
    let body_height = assets.lines(&status, body_style, 568.).clamp(1, 4) as f32 * 27.8;
    let height = 36. + 34. + 14. + body_height + 28. + actions.len() as f32 * 80. + 16.;
    let panel = Rect::new(640., (1080. - height) / 2., 640., height);
    out.modal = Some(panel);
    out.shadow(panel, 28., 100., 24., 0.47);
    out.draw.push(Draw::RoundedGradient(
        panel,
        28.,
        c(0x34383b, 0.98),
        c(0x24282d, 0.99),
    ));
    out.border(panel, 28., 1., c(0xffffff, 0.12));
    let title = ellipsize(assets, &panel_state.title, title_style, 568.);
    out.text(
        &title,
        Rect::new(panel.x + 36., panel.y + 36., 568., 34.),
        title_style,
        c(0xffffff, 0.96),
        false,
    );
    out.text(
        &status,
        Rect::new(panel.x + 36., panel.y + 84., 568., body_height),
        body_style,
        c(0xf5f5f5, 0.72),
        false,
    );
    let first_y = panel.y + 84. + body_height + 28.;
    for (index, action) in actions.iter().enumerate() {
        let rect = Rect::new(
            panel.x + 28.,
            first_y + index as f32 * 80.,
            panel.w - 56.,
            68.,
        );
        let target = Target::SeerrAction(index);
        let focused = state.focus == target;
        let label = match action {
            SeerrAction::Movie => language.t("seerrRequest").to_owned(),
            SeerrAction::Latest(season) => {
                language.format("seerrRequestSeason", &[("season", &season.to_string())])
            }
            SeerrAction::All => language.t("seerrRequestAll").to_owned(),
            SeerrAction::Nuvio => language.t("watchInNuvio").to_owned(),
            SeerrAction::Retry => language.t("seerrRetry").to_owned(),
            SeerrAction::Close => language.t("close").to_owned(),
        };
        let primary = !matches!(action, SeerrAction::Close);
        out.shape(
            rect,
            14.,
            if primary {
                c(0x3d7be0, if focused { 1. } else { 0.3 })
            } else {
                c(0xffffff, if focused { 0.96 } else { 0.10 })
            },
        );
        let label_style = text(20.8, 600, -0.02);
        out.text(
            &label,
            Rect::new(rect.x + 20., rect.y + 20., rect.w - 40., 28.),
            label_style,
            if focused && !primary {
                c(0x2c2c2c, 1.)
            } else {
                c(0xffffff, 0.96)
            },
            true,
        );
        out.control(target, rect, false);
    }
}

fn delete_confirmation(out: &mut Scene, state: &State, assets: &Assets, id: &str) {
    let language = state.preferences.language;
    let background = matches!(state.overlay, Some(Overlay::BackgroundDelete { .. }));
    let deleting = if background {
        state.deleting_wallpaper.as_deref() == Some(id)
    } else {
        state.uninstalling.as_deref() == Some(id)
    };
    let warning_key = if background {
        "deleteBackgroundWarning"
    } else {
        "deleteAppWarning"
    };
    let deleting_key = if background {
        "deletingBackground"
    } else {
        "deletingApp"
    };
    let delete_key = if background {
        "deleteBackground"
    } else {
        "deleteApp"
    };
    let title = state
        .inventory
        .apps
        .iter()
        .find(|app| app.id == id)
        .map_or(id, |app| state.preferences.app_title(app));
    let body_style = text(20.8, 600, -0.02).leading(1.5);
    let body = language.format(
        if deleting { deleting_key } else { warning_key },
        &[("app", title)],
    );
    // Status changes must not move the confirmation buttons under the pointer.
    let warning = language.format(warning_key, &[("app", title)]);
    let body_height = assets
        .lines(&warning, body_style, 568.)
        .max(assets.lines(language.t(deleting_key), body_style, 568.))
        .max(1) as f32
        * 31.2;
    let height = 244. + body_height;
    let panel = Rect::new(640., (1080. - height) / 2., 640., height);
    out.modal = Some(panel);
    out.shadow(panel, 28., 100., 24., 0.47);
    out.draw.push(Draw::RoundedGradient(
        panel,
        28.,
        c(0x34383b, 0.98),
        c(0x24282d, 0.99),
    ));
    out.border(panel, 28., 1., c(0xffffff, 0.12));
    out.text(
        body,
        Rect::new(panel.x + 36., panel.y + 36., 568., body_height),
        body_style,
        c(0xf5f5f5, 0.75),
        true,
    );
    for (index, (target, label)) in [
        (Target::ConfirmDelete, delete_key),
        (Target::CancelDelete, "cancel"),
    ]
    .into_iter()
    .enumerate()
    {
        let rect = Rect::new(
            panel.x + 28.,
            panel.y + panel.h - 184. + index as f32 * 80.,
            panel.w - 56.,
            68.,
        );
        let focused = state.focus == target;
        let disabled = target == Target::ConfirmDelete && deleting;
        let label_style = text(20.8, 600, -0.02);
        let label_height = label_style.size * label_style.line_height;
        out.shape(
            rect,
            14.,
            if index == 0 {
                c(
                    0xd63b35,
                    if disabled {
                        0.15
                    } else if focused {
                        1.
                    } else {
                        0.25
                    },
                )
            } else {
                c(0xffffff, if focused { 0.96 } else { 0.10 })
            },
        );
        out.text(
            language.t(label),
            Rect::new(
                rect.x + 20.,
                rect.y + (rect.h - label_height) / 2.,
                rect.w - 40.,
                label_height,
            ),
            label_style,
            if index == 1 && focused {
                c(0x242424, 1.)
            } else {
                WHITE
            },
            true,
        );
        if !disabled {
            out.control(target, rect, false);
        }
    }
}

/// Renaming an app with the TV's own keyboard (B191), which has no text field: what is typed,
/// under the app's own name, above the keyboard.
fn app_rename_field(out: &mut Scene, state: &State) {
    let language = state.preferences.language;
    let own = state
        .renaming_app
        .as_deref()
        .and_then(|id| state.inventory.apps.iter().find(|app| app.id == id))
        .map_or("", |app| app.title.as_str());
    let panel = Rect::new(560., 120., 800., 168.);
    out.shadow(panel, 27.2, 90., 20., 0.45);
    out.draw.push(Draw::RoundedGradient(
        panel,
        27.2,
        c(0x34383b, 0.98),
        c(0x24282d, 1.),
    ));
    out.border(panel, 27.2, 1., c(0xffffff, 0.12));
    out.text(
        language.t("renameInput"),
        Rect::new(panel.x + 32., panel.y + 24., 360., 30.),
        text(22.4, 600, -0.02),
        c(0xffffff, 0.7),
        false,
    );
    out.text(
        own,
        Rect::new(panel.x + 400., panel.y + 24., 368., 30.),
        text(22.4, 500, -0.02),
        c(0xffffff, 0.55),
        false,
    );
    let field = Rect::new(panel.x + 24., panel.y + 72., panel.w - 48., 64.);
    out.shape(field, 20., c(0x171c20, 0.72));
    out.text(
        format!("{}|", state.app_name_draft),
        Rect::new(field.x + 24., field.y + 15., field.w - 48., 34.),
        text(27.2, 600, -0.02),
        WHITE,
        false,
    );
}

fn keyboard(out: &mut Scene, state: &State, assets: &Assets) {
    let language = state.preferences.language;
    let panel = Rect::new(350., 290., 1220., 530.);
    out.modal = Some(panel);
    out.shadow(panel, 27.2, 90., 20., 0.45);
    out.draw.push(Draw::RoundedGradient(
        panel,
        27.2,
        c(0x34383b, 0.98),
        c(0x24282d, 1.),
    ));
    out.border(panel, 27.2, 1., c(0xffffff, 0.12));
    out.text(
        match state.keyboard_field {
            TextField::Location => language.t("cityPostcode"),
            TextField::Name => language.t("greetingName"),
            TextField::InputName => language.t("inputName"),
            TextField::AppName => language.t("renameInput"),
            TextField::CollectionName => language.t("newCollection"),
            TextField::Apps => language.t("findApp"),
        },
        Rect::new(389., 324., 1000., 44.),
        text(37.6, 500, -0.055).leading(1.1),
        WHITE,
        false,
    );
    let close = Rect::new(1497., 328., 33.6, 33.6);
    out.icon(assets, "close", close.inset(7.6), WHITE);
    out.control(Target::CloseDialog, close, false);
    if state.focus == Target::CloseDialog {
        out.border(close, 16.8, 2., WHITE);
    }
    out.shape(Rect::new(389., 390., 1142., 56.), 28., c(0x171c20, 0.72));
    out.icon(
        assets,
        "search",
        Rect::new(409., 408., 20., 20.),
        c(0xeeeeee, 0.73),
    );
    out.text(
        format!("{}|", state.editing_text()),
        Rect::new(446., 406., 1058., 25.),
        text(20.8, 400, -0.02),
        WHITE,
        false,
    );
    for (index, key) in KEYS.iter().enumerate() {
        let label = match *key {
            "Space" => language.t("space"),
            "Delete" => language.t("delete"),
            "Clear" => language.t("clear"),
            "Done" => language.t("done"),
            _ => key,
        };
        let rect = Rect::new(
            389. + (index % 10) as f32 * 115.6,
            474. + (index / 10) as f32 * 74.,
            101.6,
            60.,
        );
        let focused = state.focus == Target::Key(index);
        out.pill(rect, focused, false);
        let mut style = text(18.4, 550, -0.02);
        let width = assets.width(label, style);
        if width > rect.w - 12. {
            style.size *= (rect.w - 12.) / width;
        }
        out.text(
            label,
            Rect::new(rect.x, rect.y + 18., rect.w, 25.),
            style,
            if focused { c(0x2c2c2c, 1.) } else { WHITE },
            true,
        );
        out.control(Target::Key(index), rect, false);
    }
}

fn toast(out: &mut Scene, state: &State, assets: &Assets, notice: &str) {
    let start = out.draw.len();
    let notice = notice.trim_end_matches(['.', '。']);
    let style = text(20.8, 550, -0.02);
    let width = (assets.width(notice, style).ceil() + 42.).clamp(42., 1856.);
    let text_height =
        assets.lines(notice, style, width - 40.) as f32 * style.size * style.line_height;
    let height = 20. + text_height;
    let rect = Rect::new(960. - width / 2., 1080. - 51.2 - height, width, height);
    out.shadow(rect, 16., 18., 4., 0.06);
    out.shape(rect, 16., c(0x171c20, 0.72));
    out.border(rect, 16., 1., c(0xffffff, 0.07));
    out.text(
        notice,
        Rect::new(rect.x + 20., rect.y + 10., width - 40., text_height),
        style,
        WHITE,
        true,
    );
    if state.focus == Target::DismissNotice {
        out.border(rect, 16., 2., WHITE);
    }
    if state.overlay.is_none() {
        out.control(Target::DismissNotice, rect, false);
    }
    if !state.preferences.reduced_motion
        && let Some((_, opened)) = &state.notice
    {
        out.fade(start, (opened.elapsed().as_secs_f32() / 0.12).min(1.), 1.);
    }
}

/// A corner-less, borderless fill of the whole logical screen.
fn full_screen_fill(draw: &Draw) -> bool {
    let whole = |r: &Rect| r.x <= 0. && r.y <= 0. && r.x + r.w >= 1920. && r.y + r.h >= 1080.;
    match draw {
        Draw::Shape(rect, radius, border, _) => whole(rect) && *radius <= 0. && *border <= 0.,
        Draw::RoundedGradient(rect, radius, ..) => whole(rect) && *radius <= 0.,
        _ => false,
    }
}

fn short_month(month: time::Month) -> &'static str {
    use time::Month::*;
    match month {
        January => "Jan",
        February => "Feb",
        March => "Mar",
        April => "Apr",
        May => "May",
        June => "Jun",
        July => "Jul",
        August => "Aug",
        September => "Sep",
        October => "Oct",
        November => "Nov",
        December => "Dec",
    }
}

/// The Discover page: Unsplash suggestions for the gallery's collection, four across.
fn discover_page(out: &mut Scene, state: &State, assets: &Assets) {
    use crate::state::SuggestionStatus;
    let s = state.scroll;
    let discover = &state.discover;
    let heading = format!(
        "Unsplash photos for \u{201c}{}\u{201d} · OK adds one to {}",
        discover.query,
        crate::collections::name(&discover.collection)
    );
    out.text(
        &heading,
        Rect::new(640., 164.8 - s, 1120., 28.),
        text(19.2, 500, 0.),
        c(0xffffff, 0.72),
        false,
    );
    let (w, h, gap, pitch) = (265., 149., 20., 149. + 44.);
    for (index, item) in discover.photos.iter().enumerate() {
        let rect = Rect::new(
            640. + (index % 4) as f32 * (w + gap),
            212. + (index / 4) as f32 * pitch - s,
            w,
            h,
        );
        out.shadow(rect, 12., 12., 3., 0.13);
        out.image(
            item.suggestion.thumbnail.to_string_lossy().into_owned(),
            rect,
            12.,
            false,
        );
        out.border(rect, 12., 1., c(0xffffff, 0.086));
        // Saved here already (now or earlier, in any collection): dimmed with a check.
        let owner = (item.status != SuggestionStatus::Adding)
            .then(|| state.suggestion_owner(&item.suggestion.photo.id))
            .flatten();
        if item.status == SuggestionStatus::Added || owner.is_some() {
            out.shape(rect, 12., c(0x101213, 0.45));
        }
        let badge = match item.status {
            _ if owner.is_some() => Some(("✓", 0xcfe3d2, 0x17261b)),
            SuggestionStatus::Ready => None,
            SuggestionStatus::Adding => Some(("…", 0x101213, 0xffffff)),
            SuggestionStatus::Added => Some(("✓", 0xcfe3d2, 0x17261b)),
            SuggestionStatus::Failed => Some(("!", 0xe8a99d, 0x2b1511)),
        };
        if let Some((mark, fill, ink)) = badge {
            let spot = Rect::new(rect.x + 10., rect.y + 10., 30., 30.);
            out.shape(spot, 15., c(fill, 0.92));
            out.text(mark, spot, text(17.6, 650, 0.), c(ink, 1.), true);
        }
        if state.focus == Target::Suggestion(index) {
            out.border(rect.inset(-3.), 15., 3., WHITE);
        }
        let caption = match &owner {
            Some(collection) => format!("In {collection}"),
            None => item.suggestion.photo.name.clone(),
        };
        out.text(
            &caption,
            Rect::new(rect.x + 2., rect.y + h + 8., w - 4., 22.),
            text(15.2, 500, 0.),
            c(0xffffff, if owner.is_some() { 0.85 } else { 0.6 }),
            false,
        );
        // Scrollable, so moving focus through a long list keeps the card in view.
        out.control(Target::Suggestion(index), rect, true);
    }
    let rows = discover.photos.len().div_ceil(4) as f32;
    let more = if discover.loading {
        "Searching Unsplash…".to_string()
    } else if let Some(error) = &discover.error {
        error.clone()
    } else if discover.photos.is_empty() {
        "No photos found".to_string()
    } else if discover.exhausted {
        "No more suggestions".to_string()
    } else {
        "More suggestions".to_string()
    };
    row(
        out,
        state,
        assets,
        Row {
            target: Target::MoreSuggestions,
            rect: Rect::new(640., 212. + rows * pitch - s, 1120., 72.),
            title: &more,
            icon: Some("refresh"),
            value: None,
            description: None,
            selected: false,
            chevron: false,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::device_icon;
    use crate::model::{Input, InputMode, Preferences, demo_inventory};

    #[test]
    fn four_inputs_share_one_row_and_their_text_fits_every_language() {
        let assets = assets();
        let mut state = State::new(Preferences::default());
        let mut inventory = demo_inventory();
        // The longest status per card: renamed, no signal, no device, unknown cable.
        inventory.inputs[0].signal = Some(false);
        inventory.inputs.push(Input {
            id: "com.webos.app.hdmi4".into(),
            title: "HDMI 4".into(),
            port: "HDMI 4".into(),
            connected: None,
            signal: None,
            device: None,
        });
        state.set_inventory(inventory, None);
        state
            .preferences
            .set_input_name("com.webos.app.hdmi1", "PS5");
        // The widest custom name allowed (W is the widest test glyph) must ellipsize.
        let widest = "W".repeat(crate::model::INPUT_NAME_LIMIT);
        state
            .preferences
            .set_input_name("com.webos.app.hdmi2", &widest);
        for id in ["com.webos.app.hdmi3", "com.webos.app.hdmi4"] {
            state
                .preferences
                .input_modes
                .insert(id.into(), InputMode::On);
        }
        for language in Language::ALL {
            state.preferences.language = language;
            let mut scene = Scene::new();
            home(&mut scene, &state, &assets, OffsetDateTime::UNIX_EPOCH);
            let cards: Vec<_> = scene
                .controls
                .iter()
                .filter(|control| matches!(control.target, Target::Input(_)))
                .map(|control| control.rect)
                .collect();
            assert_eq!(cards.len(), 4);
            assert!(cards.iter().all(|card| card.y == cards[0].y));
            assert!((cards[3].x + cards[3].w - 1836.).abs() < 0.01);
            assert!(scene.draw.iter().any(|draw| matches!(
                draw,
                Draw::Text(value, _, style, ..) if value.starts_with('W') && value.ends_with('…')
                    && style.size == 18.
            )));
            for draw in &scene.draw {
                let Draw::Text(value, rect, style, ..) = draw else {
                    continue;
                };
                if !cards.iter().any(|card| {
                    rect.x >= card.x
                        && rect.x + rect.w <= card.x + card.w
                        && rect.y > card.y
                        && rect.y < card.y + card.h
                }) {
                    continue;
                }
                // One line, still readable from the couch.
                assert!(
                    assets.width(value, *style) <= rect.w,
                    "{language:?}: {value}"
                );
                assert!(
                    style.size >= 14.,
                    "{language:?}: {value} at {}px",
                    style.size
                );
            }
        }
    }

    #[test]
    fn playstation_input_aliases_allow_device_categories() {
        for label in [
            "PS5 Game Console",
            "ps4 game console",
            "Sony PS5 (Game Console)",
            "PS3 - Console",
            "PS2",
            "PS1",
            "PS 5",
            "PlayStation 5 Game Console",
        ] {
            assert_eq!(device_icon(label), "playstation", "{label}");
        }
        assert_eq!(device_icon("Game Console"), "console");
        assert_eq!(device_icon("PS50 Game Console"), "console");
        assert_eq!(device_icon("UPS5"), "hdmi");

        let mut input = demo_inventory().inputs.remove(0);
        input.title = "PS5 Game Console".into();
        assert_eq!(detected_input_icon(&input, None), "playstation");
        assert_eq!(
            detected_input_icon(&input, Some("Living room")),
            "playstation"
        );
        input.title = "Game Console".into();
        assert_eq!(
            detected_input_icon(&input, Some("PS5 Game Console")),
            "playstation"
        );
        assert_eq!(detected_input_icon(&input, Some("Xbox")), "xbox");
    }

    #[test]
    fn clock_digits_take_equal_cells_so_the_time_keeps_its_width() {
        let assets = Assets {
            root: PathBuf::new(),
            version: "test".into(),
            metrics: BTreeMap::from([(
                "600".into(),
                crate::font_metrics::Advances::Individual(BTreeMap::from([
                    ('0', 0.6),
                    ('1', 0.35),
                    ('3', 0.55),
                    ('9', 0.58),
                    (':', 0.25),
                ])),
            )]),
            artwork: crate::app_artwork::Service::new(false),
        };
        let style = text(100., 600, 0.);
        assert_eq!(
            tabular_width(&assets, "11:11", style),
            tabular_width(&assets, "10:39", style)
        );
        // Each digit sits centred in its cell; the colon keeps its own width.
        let parts = tabular(&assets, "10:39", style, 0., 0., 100.);
        let cell = digit_cell(&assets, style);
        let one = &parts[0].1;
        assert!((one.x + one.w / 2. - (1. + cell / 2. + 1.)).abs() < 1.5);
        assert_eq!(steady("10:39"), "00:00");
    }

    fn assets() -> Assets {
        Assets {
            root: PathBuf::new(),
            version: "test".into(),
            metrics: BTreeMap::from([
                (
                    "display-500".into(),
                    crate::font_metrics::Advances::Individual(BTreeMap::from([('W', 1.)])),
                ),
                (
                    "500".into(),
                    crate::font_metrics::Advances::Individual(BTreeMap::from([('W', 1.2)])),
                ),
                (
                    "fallback-500".into(),
                    crate::font_metrics::Advances::Individual(BTreeMap::from([
                        ('界', 1.),
                        ('한', 1.),
                    ])),
                ),
            ]),
            artwork: crate::app_artwork::Service::new(false),
        }
    }

    #[test]
    fn settings_breadcrumbs_use_equal_gaps_and_only_highlight_the_leaf() {
        let assets = assets();
        let mut state = State::new(Preferences::default());
        state.open(2);
        state.section = 2;
        state.subpage = Some(Subpage::DateFormat);
        for language in Language::ALL {
            state.preferences.language = language;
            for focused in [false, true] {
                state.focus = if focused {
                    Target::Sidebar(2)
                } else {
                    Target::Setting(0)
                };
                let mut scene = Scene::new();
                settings_sidebar(&mut scene, &state, &assets);
                let parts: Vec<_> = scene
                    .draw
                    .iter()
                    .filter_map(|draw| match draw {
                        Draw::Text(label, rect, style, color, _)
                            if (rect.y - (356.3 + 84.)).abs() < 0.001 =>
                        {
                            Some((label, rect, style, color))
                        }
                        _ => None,
                    })
                    .collect();
                assert_eq!(parts.len(), 3);
                assert_eq!(parts[0].0, language.t("widgets"));
                assert_eq!(parts[1].0, language.t("date"));
                assert_eq!(parts[2].0, language.t("dateFormat"));
                assert_eq!(parts[0].3, parts[1].3);
                assert!(parts[2].3[3] > parts[1].3[3]);
                let chevrons: Vec<_> = scene
                    .draw
                    .iter()
                    .filter_map(|draw| match draw {
                        Draw::TintedImage(_, rect, _, _, color)
                            if (rect.y - (359.8 + 84.)).abs() < 0.001 =>
                        {
                            assert_eq!(color, parts[0].3);
                            Some(rect)
                        }
                        _ => None,
                    })
                    .collect();
                assert_eq!(chevrons.len(), 2);
                for (index, chevron) in chevrons.iter().enumerate() {
                    let (label, rect, style, _) = parts[index];
                    let left_gap = chevron.x - rect.x - assets.width(label, *style);
                    let right_gap = parts[index + 1].1.x - chevron.x - chevron.w;
                    assert!((left_gap - 6.).abs() < 0.001);
                    assert!((right_gap - 6.).abs() < 0.001);
                }
            }
        }
    }

    #[test]
    fn upload_button_padding_tracks_the_label_in_every_language() {
        let assets = assets();
        let mut state = State::new(Preferences::default());
        state.open(2);
        state.section = 1;
        for language in Language::ALL {
            state.preferences.language = language;
            let label = language.t("uploadWallpaper");
            let label_width = assets.width(label, text(20.8, 550, -0.02));
            let mut scene = Scene::new();
            settings(&mut scene, &state, &assets, OffsetDateTime::UNIX_EPOCH);
            let button = scene
                .controls
                .iter()
                .find(|control| control.target == Target::UploadWallpaper)
                .unwrap()
                .rect;
            let title = scene
                .draw
                .iter()
                .find_map(|draw| match draw {
                    Draw::Text(value, rect, ..) if value == label => Some(rect),
                    _ => None,
                })
                .unwrap();
            let right_padding = button.x + button.w - title.x - label_width;
            assert!((24.2..25.6).contains(&right_padding));
        }
    }

    #[test]
    fn rotation_in_options_keeps_its_state_right_aligned() {
        let assets = assets();
        let mut state = State::new(Preferences::default());
        state.open(2);
        state.section = 1;
        state.subpage = Some(Subpage::WallpaperOptions);
        let label = state.preferences.language.t("wallpaperCycle");
        let label_width = assets.width(label, text(20.8, 550, -0.02));
        for enabled in [false, true] {
            state.preferences.wallpaper_cycle = enabled;
            let mut scene = Scene::new();
            settings(&mut scene, &state, &assets, OffsetDateTime::UNIX_EPOCH);
            let button = scene
                .controls
                .iter()
                .find(|control| control.target == Target::WallpaperCycle)
                .unwrap()
                .rect;
            let title = scene
                .draw
                .iter()
                .find_map(|draw| match draw {
                    Draw::Text(value, rect, ..) if value == label => Some(rect),
                    _ => None,
                })
                .unwrap();
            let state_label =
                state
                    .preferences
                    .language
                    .t(if enabled { "cycle15m" } else { "stateOff" });
            let (value, style) = scene
                .draw
                .iter()
                .find_map(|draw| match draw {
                    Draw::Text(label, rect, style, ..) if label == state_label => {
                        Some((rect, style))
                    }
                    _ => None,
                })
                .unwrap();
            assert!(style.align_right);
            assert!((button.x + button.w - value.x - value.w - 24.2).abs() < 0.001);
            assert!(value.x > title.x + label_width);
            assert_eq!(button.w, 1120.);
        }
    }

    #[test]
    fn short_greetings_keep_their_original_style_and_geometry() {
        let assets = assets();
        for name in ["", "Ana"] {
            let state = State::new(Preferences {
                greeting_name: name.into(),
                show_weather: false,
                ..Preferences::default()
            });
            let mut scene = Scene::new();
            home(&mut scene, &state, &assets, OffsetDateTime::UNIX_EPOCH);
            let greeting = state.preferences.language.greeting(0, name);
            let (rect, style) = scene
                .draw
                .iter()
                .find_map(|draw| match draw {
                    Draw::Text(value, rect, style, ..) if value == &greeting => Some((rect, style)),
                    _ => None,
                })
                .unwrap();
            assert_eq!((rect.x, rect.y, rect.w, rect.h), (84., 265., 1500., 95.));
            assert_eq!(style.size, 90.4);
            assert_eq!(style.weight, 500);
            assert_eq!(style.tracking, -0.065);
        }
    }

    #[test]
    fn long_localized_greetings_fit_on_one_line_without_changing_the_name() {
        let assets = assets();
        let base = text(90.4, 500, -0.065).leading(1.05);
        for language in Language::ALL {
            for hour in [2, 9, 15, 20] {
                for name in [
                    "W".repeat(40),
                    "界".repeat(40),
                    "한".repeat(40),
                    "Alexandra Catherine Elizabeth Montgomery".into(),
                ] {
                    let greeting = language.greeting(hour, &name);
                    let fitted = assets.fit_text(&greeting, base, 1500.);
                    assert!(fitted.size > 0. && fitted.size < base.size);
                    assert!(assets.width(&greeting, fitted) < 1500.);
                    assert_eq!(assets.lines(&greeting, fitted, 1500.), 1);
                    assert!(greeting.contains(&name));
                }
            }
        }
    }

    #[test]
    fn fitting_remeasures_when_shrinking_changes_the_optical_font() {
        let assets = assets();
        let greeting = "W".repeat(100);
        let fitted = assets.fit_text(&greeting, text(90.4, 500, -0.065), 1500.);
        assert!(fitted.size < 32.);
        assert!(assets.width(&greeting, fitted) < 1500.);
        assert_eq!(assets.lines(&greeting, fitted, 1500.), 1);
    }

    #[test]
    fn shrinking_a_greeting_preserves_weather_favorites_and_control_positions() {
        let assets = assets();
        for show_weather in [false, true] {
            let mut state = State::new(Preferences {
                greeting_name: "Ana".into(),
                show_weather,
                ..Preferences::default()
            });
            state.set_inventory(demo_inventory(), None);
            let mut original = Scene::new();
            home(&mut original, &state, &assets, OffsetDateTime::UNIX_EPOCH);
            state.preferences.greeting_name = "W".repeat(40);
            let mut fitted = Scene::new();
            home(&mut fitted, &state, &assets, OffsetDateTime::UNIX_EPOCH);
            for (before, after) in original.draw.iter().zip(&fitted.draw) {
                if let (
                    Draw::Text(old, rect, old_style, ..),
                    Draw::Text(new, fitted_rect, style, ..),
                ) = (before, after)
                {
                    if old == new {
                        assert_eq!(
                            (rect.x, rect.y, rect.w, rect.h),
                            (fitted_rect.x, fitted_rect.y, fitted_rect.w, fitted_rect.h)
                        );
                        assert_eq!(old_style.size, style.size);
                    } else {
                        assert_eq!(
                            new,
                            &state
                                .preferences
                                .language
                                .greeting(0, &state.preferences.greeting_name)
                        );
                        assert!(
                            (rect.y + rect.h / 2. - fitted_rect.y - fitted_rect.h / 2.).abs()
                                < 0.001
                        );
                        assert!(style.size * style.line_height <= fitted_rect.h);
                    }
                }
            }
            assert_eq!(original.controls.len(), fitted.controls.len());
            for (before, after) in original.controls.iter().zip(&fitted.controls) {
                assert_eq!(before.target, after.target);
                assert_eq!(
                    (before.rect.x, before.rect.y, before.rect.w, before.rect.h),
                    (after.rect.x, after.rect.y, after.rect.w, after.rect.h)
                );
            }
        }
    }

    #[test]
    fn hidden_home_widgets_collapse_without_moving_favorites_or_inputs() {
        let assets = assets();
        let mut state = State::new(Preferences::default());
        state.set_inventory(demo_inventory(), None);
        let mut original = Scene::new();
        home(&mut original, &state, &assets, OffsetDateTime::UNIX_EPOCH);
        let weather_y = |scene: &Scene| {
            scene
                .controls
                .iter()
                .find(|control| control.target == Target::WeatherConfigure)
                .unwrap()
                .rect
                .y
        };
        let original_y = weather_y(&original);
        for show_date in [false, true] {
            for show_greeting in [false, true] {
                state.preferences.show_date = show_date;
                state.preferences.show_greeting = show_greeting;
                let mut rendered = Scene::new();
                home(&mut rendered, &state, &assets, OffsetDateTime::UNIX_EPOCH);
                let removed = if show_date { 0. } else { 41.8 }
                    + if show_greeting { 0. } else { 94.92 + 18.4 };
                assert!((weather_y(&rendered) - (original_y - removed)).abs() < 0.001);
                for control in original
                    .controls
                    .iter()
                    .filter(|control| matches!(control.target, Target::App(_) | Target::Input(_)))
                {
                    let other = rendered
                        .controls
                        .iter()
                        .find(|other| other.target == control.target)
                        .unwrap();
                    assert_eq!(
                        (control.rect.x, control.rect.y),
                        (other.rect.x, other.rect.y)
                    );
                }
                if show_date && !show_greeting {
                    let date_y = rendered
                        .draw
                        .iter()
                        .find_map(|draw| match draw {
                            Draw::Text(label, rect, ..)
                                if label
                                    == &state
                                        .preferences
                                        .language
                                        .date(OffsetDateTime::UNIX_EPOCH) =>
                            {
                                Some(rect.y)
                            }
                            _ => None,
                        })
                        .unwrap();
                    // Weather's control includes padding around the summary itself.
                    assert!((weather_y(&rendered) - date_y).abs() < 60.);
                }
            }
        }
    }
}
