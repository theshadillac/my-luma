use super::*;
use crate::{model::BACKGROUNDS, renderer::Draw, wallpapers::Wallpaper};

fn custom(index: u32) -> Wallpaper {
    Wallpaper {
        collection: None,
        credit: None,
        id: format!("custom-{index:032x}"),
        directory: PathBuf::from(format!("/preview/wallpapers/custom-{index:032x}")),
        unsplash: None,
        has_original: true,
    }
}

#[test]
fn upload_sits_left_of_options_and_both_remain_fixed_in_every_language() {
    let mut state = ready();
    state.open(2);
    state.section = 1;
    for language in crate::i18n::Language::ALL {
        state.preferences.language = language;
        state.scroll = 0.;
        let before = controls(&state);
        let find = |all: &[crate::state::Control], target: Target| {
            all.iter().find(|c| c.target == target).unwrap().rect
        };
        let options = find(&before, Target::WallpaperOptions);
        let upload = find(&before, Target::UploadWallpaper);
        // Gradient and rotation moved into Options.
        assert!(
            !before
                .iter()
                .any(|c| matches!(c.target, Target::WallpaperCycle | Target::WallpaperGradient))
        );
        assert!(upload.x >= 640., "{}: {}", language.code(), upload.x);
        assert_eq!(upload.x + upload.w + 20., options.x);
        assert_eq!(options.x + options.w, 1760.);
        assert_eq!(options.y, upload.y);
        state.scroll = 500.;
        let after = controls(&state);
        for target in [Target::WallpaperOptions, Target::UploadWallpaper] {
            let old = before.iter().find(|c| c.target == target).unwrap();
            let new = after.iter().find(|c| c.target == target).unwrap();
            assert_eq!(
                (old.rect.x, old.rect.y, old.rect.w),
                (new.rect.x, new.rect.y, new.rect.w)
            );
            assert!(!new.scrollable);
        }
    }
}

#[test]
fn options_lists_gradient_rotation_and_the_wallpaper_look_and_returns_to_its_button() {
    use crate::state::{HOLIDAY_REMINDERS_ROW, Subpage};
    let mut state = ready();
    state.preferences.reduced_motion = true;
    state.open(2);
    state.section = 1;
    state.focus = Target::WallpaperOptions;
    assert!(state.activate().is_empty());
    assert_eq!(state.subpage, Some(Subpage::WallpaperOptions));
    assert_eq!(state.focus, Target::WallpaperGradient);
    let shown = |state: &State| -> Vec<Target> {
        controls(state)
            .into_iter()
            .filter(|c| c.rect.x >= 640. && c.rect.y > 150.)
            .map(|c| c.target)
            .collect()
    };
    assert!(shown(&state).contains(&Target::Setting(HOLIDAY_REMINDERS_ROW)));
    state.preferences.holiday_mode = crate::collections::HolidayMode::Off;
    assert!(!shown(&state).contains(&Target::Setting(HOLIDAY_REMINDERS_ROW)));
    state.direction(Direction::Down, &controls(&state));
    assert_eq!(state.focus, Target::WallpaperCycle);
    state.direction(Direction::Left, &controls(&state));
    assert!(state.subpage.is_none());
    assert_eq!(state.focus, Target::WallpaperOptions);
    state.activate();
    state.back();
    assert!(state.subpage.is_none());
    assert_eq!(state.focus, Target::WallpaperOptions);
}

#[test]
fn cycling_button_toggles_on_off_without_opening_a_page_or_moving_controls() {
    let mut state = ready();
    state.open(2);
    state.section = 1;
    state.focus = Target::UploadWallpaper;
    state.direction(Direction::Right, &controls(&state));
    assert_eq!(state.focus, Target::WallpaperOptions);
    state.activate();
    state.direction(Direction::Down, &controls(&state));
    assert_eq!(state.focus, Target::WallpaperCycle);
    assert!(!state.preferences.wallpaper_cycle);
    state.scroll = 300.;
    for language in crate::i18n::Language::ALL {
        state.preferences.language = language;
        let before = controls(&state);
        assert!(scene(&state).draw.iter().any(|draw| matches!(draw, Draw::TintedImage(path, ..) if path.ends_with("ui-icons/refresh-off.lvec"))));
        assert_eq!(state.activate(), vec![Effect::Save]);
        assert!(state.preferences.wallpaper_cycle);
        assert!(state.preferences.wallpaper_changed > 0);
        assert_eq!(state.subpage, Some(crate::state::Subpage::WallpaperOptions));
        assert!(state.overlay.is_none());
        assert_eq!(state.focus, Target::WallpaperCycle);
        assert_eq!(state.scroll, 300.);
        let enabled = scene(&state);
        assert!(enabled.draw.iter().any(|draw| matches!(draw, Draw::TintedImage(path, ..) if path.ends_with("ui-icons/refresh.lvec"))));
        assert!(!enabled.draw.iter().any(|draw| matches!(draw, Draw::TintedImage(path, ..) if path.ends_with("ui-icons/refresh-off.lvec"))));
        let label = language.t("wallpaperCycle");
        assert!(
            enabled
                .draw
                .iter()
                .any(|draw| matches!(draw, Draw::Text(value, ..) if value == label))
        );
        let button = enabled
            .controls
            .iter()
            .find(|c| c.target == Target::WallpaperCycle)
            .unwrap()
            .rect;
        let title = enabled
            .draw
            .iter()
            .find_map(|draw| match draw {
                Draw::Text(value, rect, ..) if value == label => Some(rect),
                _ => None,
            })
            .unwrap();
        let (value, style) = enabled
            .draw
            .iter()
            .find_map(|draw| match draw {
                Draw::Text(label, rect, style, ..)
                    if label == language.t("cycle5m") && rect.x > button.x =>
                {
                    Some((rect, style))
                }
                _ => None,
            })
            .unwrap();
        assert!(style.align_right);
        assert!(value.x > title.x + title.w);
        assert!((button.x + button.w - value.x - value.w - 24.2).abs() < 0.001);
        for (old, new) in before.iter().zip(&enabled.controls) {
            assert_eq!(old.target, new.target);
            assert_eq!(
                (old.rect.x, old.rect.y, old.rect.w, old.rect.h),
                (new.rect.x, new.rect.y, new.rect.w, new.rect.h)
            );
        }
        // 15 min, 1 hr, 4 hr, Daily, then Off again.
        for _ in 0..4 {
            assert_eq!(state.activate(), vec![Effect::Save]);
            assert!(state.preferences.wallpaper_cycle);
        }
        assert_eq!(
            state.preferences.cycle_interval,
            crate::wallpaper_cycle::Interval::Day
        );
        assert_eq!(state.activate(), vec![Effect::Save]);
        assert!(!state.preferences.wallpaper_cycle);
    }
}

#[test]
fn gradient_toggle_is_saved_stable_and_switches_bundled_and_uploaded_images() {
    let mut state = ready();
    state.open(2);
    state.section = 1;
    state.subpage = Some(crate::state::Subpage::WallpaperOptions);
    state.focus = Target::WallpaperGradient;
    state.scroll = 0.;
    let defaults: crate::model::Preferences = serde_json::from_str("{}").unwrap();
    assert!(defaults.wallpaper_gradient);
    for language in crate::i18n::Language::ALL {
        state.preferences.language = language;
        let before = controls(&state);
        assert_eq!(state.activate(), vec![Effect::Save]);
        assert!(!state.preferences.wallpaper_gradient);
        assert_eq!(state.focus, Target::WallpaperGradient);
        assert_eq!(state.scroll, 0.);
        assert!(state.overlay.is_none());
        assert_eq!(state.subpage, Some(crate::state::Subpage::WallpaperOptions));
        let rendered = scene(&state);
        assert!(
            matches!(&rendered.draw[0], Draw::Image(path, ..) if path.ends_with("dunes-plain.jpg"))
        );
        for (old, new) in before.iter().zip(&rendered.controls) {
            assert_eq!(old.target, new.target);
            assert_eq!(
                (old.rect.x, old.rect.y, old.rect.w),
                (new.rect.x, new.rect.y, new.rect.w)
            );
        }
        let saved = serde_json::to_string(&state.preferences).unwrap();
        let restored: crate::model::Preferences = serde_json::from_str(&saved).unwrap();
        assert!(!restored.wallpaper_gradient);
        // Off, then Light and Medium lay the shaded image over the plain one, then Strong.
        for (strength, amount) in [
            (crate::model::GradientStrength::Light, 0.35),
            (crate::model::GradientStrength::Medium, 0.65),
        ] {
            assert_eq!(state.activate(), vec![Effect::Save]);
            assert!(state.preferences.wallpaper_gradient);
            assert_eq!(state.preferences.gradient_strength, strength);
            let rendered = scene(&state);
            assert!(
                matches!(&rendered.draw[0], Draw::Image(path, ..) if path.ends_with("dunes-plain.jpg"))
            );
            assert!(matches!(
                &rendered.draw[1],
                Draw::TintedImage(path, _, _, _, tint)
                    if path.ends_with("dunes.jpg") && tint[3] == amount
            ));
        }
        assert_eq!(state.activate(), vec![Effect::Save]);
        assert_eq!(
            state.preferences.gradient_strength,
            crate::model::GradientStrength::Strong
        );
        let rendered = scene(&state);
        assert!(matches!(&rendered.draw[0], Draw::Image(path, ..) if path.ends_with("dunes.jpg")));
        assert!(
            !matches!(&rendered.draw[1], Draw::TintedImage(path, ..) if path.contains("dunes"))
        );
    }
    state.direction(Direction::Down, &controls(&state));
    assert_eq!(state.focus, Target::WallpaperCycle);
    state.direction(Direction::Up, &controls(&state));
    assert_eq!(state.focus, Target::WallpaperGradient);
    let item = custom(1);
    state.preferences.background = item.id.clone();
    state.set_wallpapers(vec![item]);
    state.activate();
    assert!(
        matches!(&scene(&state).draw[0], Draw::Image(path, ..) if path.ends_with("original.jpg"))
    );
    state.wallpapers[0].has_original = false;
    assert!(
        matches!(&scene(&state).draw[0], Draw::Image(path, ..) if path.ends_with("wallpaper.jpg"))
    );
}

#[test]
fn cycling_uses_all_uploaded_ids_but_not_deleted_or_pending_deletion_entries() {
    let mut state = ready();
    state.preferences.reduced_motion = true;
    let first = custom(1);
    let second = custom(2);
    state.set_wallpapers(vec![first.clone(), second.clone()]);
    state.preferences.background = "northern-lights".into();
    state.deleting_wallpaper = Some(first.id.clone());
    let total = state.wallpapers_for_test().len();
    let mut seen = std::collections::HashSet::new();
    for step in 0..total * 2 {
        let previous = state.preferences.background.clone();
        assert!(state.cycle_wallpaper(100 + step as u64));
        assert_ne!(state.preferences.background, previous);
        assert_ne!(state.preferences.background, first.id, "pending deletion");
        seen.insert(state.preferences.background.clone());
    }
    assert!(seen.contains(&second.id));
    assert!(state.previous_background.is_none());
    // Without the pending deletion, one pass shows every wallpaper, the first upload too.
    state.deleting_wallpaper = None;
    state.preferences.rotation_queue.clear();
    let mut seen = std::collections::HashSet::new();
    for step in 0..state.wallpapers_for_test().len() {
        assert!(state.cycle_wallpaper(1_000 + step as u64));
        seen.insert(state.preferences.background.clone());
    }
    assert!(seen.contains(&first.id));
    // Deleted built-ins never come back.
    state.preferences.deleted_backgrounds = vec!["san-francisco".into()];
    for step in 0..30 {
        assert!(state.cycle_wallpaper(2_000 + step));
        assert_ne!(state.preferences.background, "san-francisco");
    }
}

#[test]
fn automatic_changes_preserve_manual_splash_across_saves_and_restart_and_manual_selection_resets_time()
 {
    let mut state = ready();
    state.preferences.background = "forest".into();
    state.preferences.wallpaper_cycle = true;
    state.preferences.wallpaper_changed = 100;
    assert!(!crate::wallpaper_cycle::due(
        true,
        crate::wallpaper_cycle::Interval::default(),
        100,
        100
    ));
    assert!(crate::wallpaper_cycle::startup_due(
        true,
        true,
        true,
        std::time::Duration::ZERO
    ));
    assert!(state.cycle_wallpaper(100));
    assert_eq!(state.background_fade, crate::state::CYCLE_FADE);
    assert_eq!(state.preferences.splash_background(), "forest");
    state.preferences.show_seconds = !state.preferences.show_seconds;
    let mut preferences: Preferences =
        serde_json::from_value(serde_json::to_value(&state.preferences).unwrap()).unwrap();
    preferences.sanitize();
    assert_eq!(preferences.splash_background(), "forest");
    let mut restored = State::new(preferences);
    assert!(restored.cycle_wallpaper(200));
    assert_eq!(restored.preferences.splash_background(), "forest");
    restored.open(2);
    restored.section = 1;
    restored.focus = Target::Background(0);
    restored.activate();
    assert_eq!(restored.activate(), vec![Effect::Save]);
    assert_eq!(restored.preferences.background, "slate");
    assert_eq!(restored.preferences.splash_background(), "slate");
    assert_eq!(restored.background_fade, crate::state::BACKGROUND_FADE);
    assert!(restored.preferences.wallpaper_changed > 200);
}

#[test]
fn former_exclusions_are_ignored_and_only_the_on_off_state_is_saved() {
    let preferences: Preferences = serde_json::from_value(serde_json::json!({
        "wallpaper_cycle": "hourly", "wallpaper_skip": ["san-francisco"], "background": "dunes"
    }))
    .unwrap();
    let mut state = State::new(preferences);
    assert!(state.preferences.wallpaper_cycle);
    assert!(state.cycle_wallpaper(100));
    assert_ne!(state.preferences.background, "dunes");
    let saved = serde_json::to_value(state.preferences).unwrap();
    assert_eq!(saved["wallpaper_cycle"], true);
    assert!(saved.get("wallpaper_skip").is_none());
}

#[test]
fn upload_is_modal_and_close_restores_its_exact_parent() {
    let mut state = ready();
    state.open(2);
    state.section = 1;
    state.focus = Target::Background(1);
    state.direction(Direction::Up, &controls(&state));
    assert_eq!(state.focus, Target::UploadWallpaper);
    assert!(state.activate().is_empty());
    assert!(matches!(state.overlay, Some(Overlay::WallpaperUpload)));
    assert_eq!(state.focus, Target::CloseDialog);
    let modal = scene(&state);
    assert!(modal.modal.is_some());
    assert_eq!(modal.controls.len(), 1);
    assert_eq!(modal.controls[0].target, Target::CloseDialog);
    state.direction(Direction::Right, &modal.controls);
    assert_eq!(state.focus, Target::CloseDialog);
    state.activate();
    assert!(state.overlay.is_none());
    assert_eq!(state.focus, Target::UploadWallpaper);
    assert_eq!(state.section, 1);
    state.direction(Direction::Down, &controls(&state));
    assert_eq!(state.focus, Target::Background(1));
}

#[test]
fn upload_stays_active_without_desktop_focus_but_requires_tv_focus() {
    let mut state = ready();
    state.open(2);
    state.section = 1;
    state.focus = Target::UploadWallpaper;
    state.activate();

    for webos in [false, true] {
        assert!(crate::wallpaper_upload_active(&state, webos, true, true));
        assert_eq!(
            crate::wallpaper_upload_active(&state, webos, false, true),
            !webos
        );
        for focused in [false, true] {
            assert!(!crate::wallpaper_upload_active(
                &state, webos, focused, false
            ));
        }
    }

    state.back();
    for webos in [false, true] {
        for focused in [false, true] {
            assert!(!crate::wallpaper_upload_active(
                &state, webos, focused, true
            ));
        }
    }
}

#[test]
fn upload_instructions_are_ordered_and_only_the_displayed_url_loses_its_slash() {
    let mut state = ready();
    state.open(2);
    state.section = 1;
    state.focus = Target::UploadWallpaper;
    state.activate();
    let url = "http://192.168.100.100:54321/AbCd1234/";
    state.wallpaper_upload = Some(Ok(crate::wallpapers::Session {
        url: url.into(),
        qr_size: 21,
        qr: vec![false; 21 * 21],
    }));
    for language in crate::i18n::Language::ALL {
        state.preferences.language = language;
        let modal = scene(&state);
        let labels: Vec<_> = modal
            .draw
            .iter()
            .filter_map(|draw| match draw {
                Draw::Text(label, rect, ..) => Some((label.as_str(), rect)),
                _ => None,
            })
            .collect();
        let mut previous_bottom = 0.;
        for label in [
            language.t("wallpaperUploadHint"),
            language.t("wallpaperUploadBrowser"),
            url.trim_end_matches('/'),
            language.t("wallpaperUploadKeepOpen"),
            language.t("wallpaperUploadPrivate"),
            language.t("close"),
        ] {
            let (_, rect) = labels.iter().find(|(text, _)| *text == label).unwrap();
            assert!(rect.y >= previous_bottom);
            previous_bottom = rect.y + rect.h;
        }
        assert!(!labels.iter().any(|(label, _)| *label == url));
        assert_eq!(modal.controls.len(), 1);
        assert_eq!(modal.controls[0].target, Target::CloseDialog);
        let panel = modal.modal.unwrap();
        let close = modal.controls[0].rect;
        assert!(panel.y + panel.h - close.y - close.h >= 40.);
    }
    let session = state.wallpaper_upload.as_ref().unwrap().as_ref().unwrap();
    assert_eq!(session.url, url);
}

#[test]
fn upload_button_is_compact_and_options_is_right_aligned_in_every_language() {
    let mut state = ready();
    state.open(2);
    state.section = 1;
    for language in crate::i18n::Language::ALL {
        state.preferences.language = language;
        let rendered = scene(&state);
        let gallery = &rendered.controls;
        let upload = gallery
            .iter()
            .find(|c| c.target == Target::UploadWallpaper)
            .unwrap()
            .rect;
        let right_card = gallery
            .iter()
            .find(|c| c.target == Target::Background(2))
            .unwrap()
            .rect;
        let options = gallery
            .iter()
            .find(|c| c.target == Target::WallpaperOptions)
            .unwrap()
            .rect;
        assert_eq!(options.x + options.w, right_card.x + right_card.w);
        assert!((88. ..=520.).contains(&upload.w));
        assert!(upload.y + upload.h < right_card.y);
        let title = rendered
            .draw
            .iter()
            .find_map(|draw| match draw {
                Draw::Text(label, rect, ..) if label == language.t("uploadWallpaper") => Some(rect),
                _ => None,
            })
            .unwrap();
        assert!((upload.x + upload.w - title.x - title.w - 24.2).abs() < 0.01);
    }
}

#[test]
fn gallery_scrolls_behind_fixed_controls_without_clipping_or_fades() {
    let mut state = ready();
    state.open(2);
    state.section = 1;
    state.set_wallpapers((1..=8).map(custom).collect());
    let before = controls(&state);
    state.wheel_scroll(&before, Some((1000., 600.)), 0, -3);
    assert!(state.scroll > 0.);
    let scrolled = scene(&state);
    for target in [
        Target::UploadWallpaper,
        Target::Sidebar(0),
        Target::Sidebar(1),
        Target::Sidebar(crate::state::SYSTEM_SECTION),
    ] {
        let old = before.iter().find(|c| c.target == target).unwrap();
        let new = scrolled
            .controls
            .iter()
            .find(|c| c.target == target)
            .unwrap();
        assert_eq!(
            (old.rect.x, old.rect.y, old.rect.w, old.rect.h),
            (new.rect.x, new.rect.y, new.rect.w, new.rect.h)
        );
        assert!(!new.scrollable);
    }
    let old = before
        .iter()
        .find(|c| c.target == Target::Background(3))
        .unwrap();
    let new = scrolled
        .controls
        .iter()
        .find(|c| c.target == Target::Background(3))
        .unwrap();
    assert_eq!(old.rect.y - new.rect.y, state.scroll);
    assert!(!scrolled.draw.iter().any(|draw| matches!(
        draw,
        Draw::Clip(Some(_)) | Draw::EdgeFade(Some(_)) | Draw::EdgeFadeX(Some(_))
    )));
    let last_card = scrolled
        .draw
        .iter()
        .rposition(|draw| {
            matches!(draw,
                Draw::Image(_, rect, ..) if rect.w == 360. && rect.h == 202.5
            )
        })
        .unwrap();
    for key in ["uploadWallpaper", "options", "settingsHome"] {
        let label = state.preferences.language.t(key);
        let fixed = scrolled
            .draw
            .iter()
            .position(|draw| {
                matches!(draw,
                    Draw::Text(text, ..) if text == label
                )
            })
            .unwrap();
        assert!(fixed > last_card, "{key} must be drawn above the gallery");
    }
    let scroll = state.scroll;
    state.wheel_scroll(&scrolled.controls, Some((300., 300.)), 0, -3);
    assert_eq!(state.scroll, scroll);
}

#[test]
fn scrolled_backgrounds_cannot_capture_upload_or_sidebar_pointer_hits() {
    let mut state = ready();
    state.open(2);
    state.section = 1;
    state.scroll = 150.;
    let gallery = controls(&state);
    let upload = gallery
        .iter()
        .find(|c| c.target == Target::UploadWallpaper)
        .unwrap()
        .rect;
    let (x, y) = upload.center();
    assert_eq!(
        state.hit_test(&gallery, x, y),
        Some(Target::UploadWallpaper)
    );
    assert_eq!(state.hit_test(&gallery, 1000., 200.), None);
    assert_eq!(
        state.hit_test(&gallery, 300., 368.),
        Some(Target::Sidebar(1))
    );
    assert_eq!(
        state.hit_test(&gallery, 900., 260.),
        Some(Target::Background(0))
    );
}

#[test]
fn remote_background_focus_stays_below_the_fixed_upload_action() {
    let mut state = ready();
    state.open(2);
    state.section = 1;
    state.set_wallpapers((1..=9).map(custom).collect());
    state.focus = Target::Background(2);
    for _ in 0..5 {
        state.direction(Direction::Down, &controls(&state));
    }
    assert!(state.scroll > 0.);
    for _ in 0..5 {
        state.direction(Direction::Up, &controls(&state));
        if matches!(state.focus, Target::Background(_)) {
            let gallery = controls(&state);
            let focused = gallery.iter().find(|c| c.target == state.focus).unwrap();
            let viewport = state.backgrounds_viewport();
            assert!(focused.rect.y >= viewport.y);
            assert!(focused.rect.y + focused.rect.h <= viewport.y + viewport.h);
        }
    }
    assert_eq!(state.focus, Target::Background(2));
    state.direction(Direction::Up, &controls(&state));
    assert_eq!(state.focus, Target::WallpaperOptions);
}

#[test]
fn custom_gallery_navigation_reveals_whole_cards_in_incomplete_rows() {
    let mut state = ready();
    state.open(2);
    state.section = 1;
    state.set_wallpapers(vec![custom(1), custom(2)]);
    state.focus = Target::Background(8);
    state.direction(Direction::Right, &controls(&state));
    assert_eq!(state.focus, Target::Background(9));
    state.direction(Direction::Right, &controls(&state));
    assert_eq!(state.focus, Target::Background(10));
    state.direction(Direction::Right, &controls(&state));
    assert_eq!(state.focus, Target::Background(10));
    state.direction(Direction::Down, &controls(&state));
    assert_eq!(state.focus, Target::Background(10));
    state.direction(Direction::Up, &controls(&state));
    assert_eq!(state.focus, Target::Background(7));
    state.direction(Direction::Down, &controls(&state));
    assert_eq!(state.focus, Target::Background(10));
    let focused = controls(&state)
        .into_iter()
        .find(|c| c.target == state.focus)
        .unwrap();
    let viewport = state.content_viewport();
    assert!(focused.rect.y >= viewport.y);
    assert!(focused.rect.y + focused.rect.h <= viewport.y + viewport.h);
}

#[test]
fn upload_discovery_does_not_apply_and_custom_selection_uses_immutable_paths() {
    let mut state = ready();
    state.open(2);
    state.section = 1;
    let item = custom(1);
    state.set_wallpapers(vec![item.clone()]);
    assert_eq!(state.preferences.background, "dunes");
    let gallery = scene(&state);
    assert!(
        gallery
            .draw
            .iter()
            .any(|draw| matches!(draw, Draw::Image(path, ..) if path == &item.thumbnail()))
    );
    state.focus = Target::Background(BACKGROUNDS.len());
    assert!(state.activate().is_empty());
    assert_eq!(state.focus, Target::UseBackground);
    assert_eq!(state.activate(), vec![Effect::Save]);
    assert_eq!(state.preferences.background, item.id);
    assert!(
        scene(&state)
            .draw
            .iter()
            .any(|draw| matches!(draw, Draw::TintedImage(path, ..) if path == &item.image()))
    );
    state.previous_background = None;
    assert!(matches!(&scene(&state).draw[0], Draw::Image(path, ..) if path == &item.image()));
    let mut restored = State::new(
        serde_json::from_slice(&serde_json::to_vec(&state.preferences).unwrap()).unwrap(),
    );
    restored.preferences.sanitize();
    assert_eq!(restored.preferences.background, item.id);
    // Missing uploads fall back without overwriting the saved selection.
    assert!(
        matches!(&scene(&restored).draw[0], Draw::Image(path, ..) if path.ends_with("wallpapers/dunes.jpg"))
    );
    restored.set_wallpapers(vec![item.clone()]);
    assert!(matches!(&scene(&restored).draw[0], Draw::Image(path, ..) if path == &item.image()));
}

#[test]
fn catalog_updates_keep_the_focused_image_and_pointer_geometry_stationary() {
    let mut state = ready();
    state.open(2);
    state.section = 1;
    let item = custom(1);
    state.set_wallpapers(vec![item.clone()]);
    state.focus = Target::Background(9);
    state.set_wallpapers(vec![custom(2), item.clone()]);
    assert_eq!(state.focus, Target::Background(10));
    assert_eq!(state.background_id(10), Some(item.id.as_str()));
    let scroll = state.scroll;
    let before = controls(&state)
        .into_iter()
        .find(|c| c.target == Target::Background(10))
        .unwrap();
    state.pointer_focus(Target::Background(10));
    assert_eq!(state.scroll, scroll);
    let after = controls(&state)
        .into_iter()
        .find(|c| c.target == Target::Background(10))
        .unwrap();
    assert_eq!((before.rect.x, before.rect.y), (after.rect.x, after.rect.y));
}

#[test]
fn background_popup_is_modal_lifts_the_same_thumbnail_and_restores_its_parent() {
    let mut state = ready();
    state.open(2);
    state.section = 1;
    state.focus = Target::Background(0);
    let before = controls(&state)
        .into_iter()
        .find(|c| c.target == state.focus)
        .unwrap()
        .rect;
    assert!(state.activate().is_empty());
    assert_eq!(state.focus, Target::UseBackground);
    assert!(matches!(
        state.overlay,
        Some(Overlay::BackgroundOptions { .. })
    ));
    let popup = scene(&state);
    assert!(popup.modal.is_some());
    assert_eq!(
        popup
            .controls
            .iter()
            .map(|c| c.target.clone())
            .collect::<Vec<_>>(),
        vec![
            Target::UseBackground,
            Target::NightBackground,
            Target::MoveBackground,
            Target::DeleteBackground
        ]
    );
    assert!(popup.draw.iter().any(|draw| matches!(draw, Draw::Image(_, rect, ..) if rect.x == before.x && rect.y == before.y && rect.w == before.w && rect.h == 202.5)));
    state.direction(Direction::Down, &popup.controls);
    assert_eq!(state.focus, Target::NightBackground);
    state.direction(Direction::Down, &scene(&state).controls);
    assert_eq!(state.focus, Target::MoveBackground);
    state.direction(Direction::Down, &scene(&state).controls);
    assert_eq!(state.focus, Target::DeleteBackground);
    state.activate();
    assert_eq!(state.focus, Target::CancelDelete);
    assert!(matches!(
        state.overlay,
        Some(Overlay::BackgroundDelete { .. })
    ));
    state.activate();
    assert_eq!(state.focus, Target::DeleteBackground);
    state.back();
    assert_eq!(state.focus, Target::Background(0));
    assert!(state.overlay.is_none());
}

#[test]
fn selected_background_has_no_delete_action_and_rejects_forced_confirmation() {
    let mut state = ready();
    state.open(2);
    state.section = 1;
    let selected = state.preferences.background.clone();
    let index = (0..state.background_count())
        .find(|&i| state.background_id(i) == Some(&selected))
        .unwrap();
    state.focus = Target::Background(index);
    state.options();
    // Use, Use at night and Move; no delete for the wallpaper in use.
    assert_eq!(scene(&state).controls.len(), 3);
    assert!(!state.can_delete_background(&selected));
    state.focus = Target::DeleteBackground;
    state.activate();
    assert!(matches!(
        state.overlay,
        Some(Overlay::BackgroundOptions { .. })
    ));
    state.overlay = Some(Overlay::BackgroundDelete {
        id: selected.clone(),
        restore: Target::Background(index),
    });
    state.focus = Target::ConfirmDelete;
    assert!(state.activate().is_empty());
    assert_eq!(state.preferences.background, selected);
    assert!(state.preferences.deleted_backgrounds.is_empty());
}

#[test]
fn every_unselected_bundled_background_can_be_removed_and_stays_removed_after_reload() {
    let mut state = ready();
    state.open(2);
    state.section = 1;
    for (id, _) in BACKGROUNDS {
        if *id == state.preferences.background {
            continue;
        }
        let index = (0..state.background_count())
            .find(|&i| state.background_id(i) == Some(id))
            .unwrap();
        state.focus = Target::Background(index);
        state.activate();
        state.focus = Target::DeleteBackground;
        state.activate();
        state.focus = Target::ConfirmDelete;
        assert_eq!(state.activate(), vec![Effect::Save]);
        assert!(state.overlay.is_none());
        assert!(!(0..state.background_count()).any(|i| state.background_id(i) == Some(id)));
        assert!(controls(&state).iter().any(|c| c.target == state.focus));
    }
    assert_eq!(state.background_count(), 1);
    let mut preferences: crate::model::Preferences =
        serde_json::from_slice(&serde_json::to_vec(&state.preferences).unwrap()).unwrap();
    preferences.sanitize();
    let restored = State::new(preferences);
    assert_eq!(restored.background_count(), 1);
    assert_eq!(restored.background_id(0), Some("dunes"));
}

#[test]
fn uploaded_deletion_is_single_flight_handles_failures_and_keeps_unrelated_focus() {
    let mut state = ready();
    state.open(2);
    state.section = 1;
    let lake = custom(1);
    let mountain = custom(2);
    state.set_wallpapers(vec![lake.clone(), mountain.clone()]);
    state.focus = Target::Background(BACKGROUNDS.len());
    state.activate();
    state.focus = Target::DeleteBackground;
    state.activate();
    state.focus = Target::ConfirmDelete;
    assert_eq!(
        state.activate(),
        vec![Effect::DeleteWallpaper(lake.id.clone())]
    );
    state.focus = Target::ConfirmDelete;
    assert!(state.activate().is_empty());
    state.wallpaper_deleted(mountain.id.clone(), Ok(()));
    assert_eq!(state.wallpapers.len(), 2);
    state.wallpaper_deleted(lake.id.clone(), Err("read-only".into()));
    assert_eq!(state.wallpapers.len(), 2);
    assert!(state.deleting_wallpaper.is_none());
    state.focus = Target::ConfirmDelete;
    assert_eq!(
        state.activate(),
        vec![Effect::DeleteWallpaper(lake.id.clone())]
    );
    state.back();
    state.focus = Target::UseBackground;
    assert!(state.activate().is_empty()); // Cannot apply an image being deleted.
    assert_eq!(state.preferences.background, "dunes");
    state.back();
    state.focus = Target::Background(BACKGROUNDS.len() + 1);
    state.wallpaper_deleted(lake.id, Ok(()));
    assert_eq!(state.focus, Target::Background(BACKGROUNDS.len()));
    assert_eq!(
        state.background_id(BACKGROUNDS.len()),
        Some(mountain.id.as_str())
    );
    assert!(state.overlay.is_none());
}

#[test]
fn filtered_bundled_entries_do_not_misidentify_custom_thumbnails_or_popup_parents() {
    let mut state = ready();
    state.open(2);
    state.section = 1;
    state.preferences.deleted_backgrounds = BACKGROUNDS
        .iter()
        .filter(|(id, _)| *id != "dunes")
        .map(|(id, _)| (*id).into())
        .collect();
    let lake = custom(1);
    state.set_wallpapers(vec![lake.clone()]);
    state.focus = Target::Background(1);
    assert!(
        scene(&state)
            .draw
            .iter()
            .any(|draw| matches!(draw, Draw::Image(path, ..) if path == &lake.thumbnail()))
    );
    state.options();
    state.set_wallpapers(vec![custom(2), lake.clone()]);
    state.back();
    assert_eq!(state.focus, Target::Background(2));
    state.options();
    assert_eq!(state.activate(), vec![Effect::Save]);
    assert_eq!(state.preferences.background, lake.id);
}

#[test]
fn removed_popup_entry_closes_safely_and_preference_sanitizing_protects_the_selection() {
    let mut state = ready();
    state.open(2);
    state.section = 1;
    state.set_wallpapers(vec![custom(1)]);
    state.focus = Target::Background(BACKGROUNDS.len());
    state.options();
    state.set_wallpapers(vec![]);
    assert!(state.overlay.is_none());
    assert!(controls(&state).iter().any(|c| c.target == state.focus));
    state.preferences.deleted_backgrounds = vec![
        "dunes".into(),
        "../bad".into(),
        "forest".into(),
        "forest".into(),
    ];
    state.preferences.sanitize();
    assert!(
        !state
            .preferences
            .deleted_backgrounds
            .iter()
            .any(|id| id == "dunes" || id == "../bad")
    );
    assert!(state.preferences.deleted_backgrounds.len() <= 1);
}

#[test]
fn collections_split_the_gallery_and_the_rotation() {
    let mut state = State::new(Preferences::default());
    let porsche = |index| Wallpaper {
        collection: Some("c:Vintage Porsche".into()),
        ..custom(index)
    };
    state.set_wallpapers(vec![custom(1), porsche(2), porsche(3)]);
    let sunday = time::PrimitiveDateTime::new(
        time::Date::from_calendar_date(2026, time::Month::November, 15).unwrap(),
        time::Time::from_hms(12, 0, 0).unwrap(),
    )
    .assume_offset(time::UtcOffset::from_hms(-7, 0, 0).unwrap());
    let wednesday = sunday + time::Duration::days(3);
    // Photos holds the built-ins and the untagged upload; Porsche holds two.
    state.refresh_collection(wednesday);
    assert_eq!(state.collection.id, crate::collections::PHOTOS);
    assert_eq!(state.collection_size("c:Vintage Porsche"), 2);
    assert_eq!(state.background_count(), BACKGROUNDS.len() + 1);
    assert!(!state.collection_due());
    // The Collections page lists Photos, Porsche, the holidays, then Porsche's schedule.
    state.open(2);
    state.section = crate::state::BACKGROUND_SECTION;
    state.focus = Target::WallpaperCollection;
    state.activate();
    assert_eq!(state.subpage, Some(crate::state::Subpage::Collections));
    let listed = state.collections();
    assert_eq!(listed[1], ("c:Vintage Porsche".to_string(), 2));
    assert_eq!(listed.len(), 2 + crate::collections::HOLIDAYS.len());
    // Its schedule row cycles Saturdays, Sundays, ...
    state.focus = Target::Choice(listed.len());
    state.activate();
    state.activate();
    assert_eq!(
        state.preferences.collection_schedules["c:Vintage Porsche"],
        crate::collections::Schedule::Sundays
    );
    // On Sunday it takes over, and only its wallpapers rotate.
    assert!(state.refresh_collection(sunday));
    assert_eq!(state.collection.id, "c:Vintage Porsche");
    assert!(state.collection_due());
    assert!(state.cycle_wallpaper_at(sunday));
    assert_eq!(
        state.wallpaper_collection(&state.preferences.background),
        "c:Vintage Porsche"
    );
    assert!(!state.collection_due());
    // Choosing Photos by hand wins for the rest of the run.
    state.focus = Target::Choice(0);
    state.activate();
    assert_eq!(state.subpage, None);
    assert_eq!(state.focus, Target::WallpaperCollection);
    state.preferences.collection_pick.as_mut().unwrap().at = sunday.unix_timestamp() + 60;
    assert!(state.refresh_collection(sunday + time::Duration::hours(2)));
    assert_eq!(state.collection.id, crate::collections::PHOTOS);
    // Moving the last Photos upload into Christmas; moving it back clears the override.
    state.gallery_collection = None;
    let photo = custom(1).id;
    state.overlay = Some(Overlay::BackgroundOptions {
        id: photo.clone(),
        restore: Target::Background(0),
    });
    state.focus = Target::MoveBackground;
    state.activate();
    assert_eq!(
        state.subpage,
        Some(crate::state::Subpage::MoveCollection(photo.clone()))
    );
    let christmas = state
        .collections()
        .iter()
        .position(|(id, _)| id == "christmas")
        .unwrap();
    state.focus = Target::Choice(christmas);
    state.activate();
    assert_eq!(state.wallpaper_collection(&photo), "christmas");
    assert_eq!(state.collection_size("christmas"), 1);
    state.overlay = Some(Overlay::BackgroundOptions {
        id: photo.clone(),
        restore: Target::Background(0),
    });
    state.focus = Target::MoveBackground;
    state.activate();
    state.focus = Target::Choice(0);
    state.activate();
    assert!(state.preferences.wallpaper_collections.is_empty());
}

#[test]
fn unsplash_wallpapers_credit_their_photographer_on_home() {
    let mut state = ready();
    let photo = Wallpaper {
        credit: Some(crate::unsplash::Credit {
            name: "Ana Lens".into(),
            link: "https://unsplash.com/@ana".into(),
        }),
        ..custom(7)
    };
    let credited = |state: &State| {
        scene(state).draw.iter().any(
            |draw| matches!(draw, Draw::Text(text, ..) if text == "Photo by Ana Lens on Unsplash"),
        )
    };
    state.set_wallpapers(vec![photo.clone()]);
    assert!(!credited(&state), "not while another wallpaper shows");
    state.preferences.background = photo.id.clone();
    assert!(credited(&state));
    state.open(2);
    assert!(!credited(&state), "Settings stays uncluttered");
}

#[test]
fn discover_suggests_unsplash_photos_for_the_collection_and_adds_them() {
    use crate::state::{Subpage, SuggestionStatus};
    let mut state = ready();
    state.open(2);
    state.section = crate::state::BACKGROUND_SECTION;
    let has = |state: &State, target: Target| {
        controls(state)
            .iter()
            .any(|control| control.target == target)
    };
    assert!(!has(&state, Target::DiscoverOpen), "only with a key saved");
    state.unsplash_ready = true;
    assert!(has(&state, Target::DiscoverOpen));
    state.focus = Target::WallpaperCollection;
    state.direction(Direction::Right, &controls(&state));
    assert_eq!(state.focus, Target::DiscoverOpen);
    // Photos searches for landscapes.
    assert_eq!(
        state.activate(),
        vec![Effect::Suggest {
            query: "landscape".into(),
            page: 1
        }]
    );
    assert_eq!(state.subpage, Some(Subpage::Discover));
    let suggestion = |index: usize| crate::wallpapers::Suggestion {
        photo: crate::unsplash::Photo {
            id: format!("p{index}"),
            thumb: "https://images.unsplash.com/p".into(),
            color: "#000".into(),
            alt: String::new(),
            name: format!("Photographer {index}"),
            profile: String::new(),
            page: String::new(),
        },
        thumbnail: PathBuf::from(format!("/preview/discover/p{index}.jpg")),
    };
    state.suggestions(1, Ok((0..24).map(suggestion).collect()));
    assert_eq!(state.focus, Target::Suggestion(0));
    for index in 0..24 {
        assert!(has(&state, Target::Suggestion(index)));
    }
    assert!(has(&state, Target::MoreSuggestions));
    // Right, then Down into the second row, then OK adds it to Photos.
    state.direction(Direction::Right, &controls(&state));
    state.direction(Direction::Down, &controls(&state));
    assert_eq!(state.focus, Target::Suggestion(5));
    assert_eq!(
        state.activate(),
        vec![Effect::AddSuggestion {
            id: "p5".into(),
            collection: crate::collections::PHOTOS.into()
        }]
    );
    assert!(state.activate().is_empty(), "not twice while adding");
    state.suggestion_added("p5", Ok(()));
    assert_eq!(state.discover.photos[5].status, SuggestionStatus::Added);
    // Down past the last row reaches More suggestions.
    state.focus = Target::Suggestion(21);
    state.direction(Direction::Down, &controls(&state));
    assert_eq!(state.focus, Target::MoreSuggestions);
    assert_eq!(
        state.activate(),
        vec![Effect::Suggest {
            query: "landscape".into(),
            page: 2
        }]
    );
    // A short page means nothing more to load; duplicates are skipped.
    state.suggestions(2, Ok(vec![suggestion(0), suggestion(30)]));
    assert_eq!(state.discover.photos.len(), 25);
    assert!(state.discover.exhausted);
    assert_eq!(
        state.focus,
        Target::Suggestion(24),
        "focus moves to the first new photo"
    );
    // The new photo is fully on screen, and moving through the grid scrolls with focus.
    let card = |state: &State, index: usize| {
        controls(state)
            .into_iter()
            .find(|c| c.target == Target::Suggestion(index))
            .unwrap()
            .rect
    };
    assert!(card(&state, 24).y + card(&state, 24).h <= state.scroll_bottom());
    for _ in 0..6 {
        state.direction(Direction::Up, &controls(&state));
        let focused = match state.focus {
            Target::Suggestion(index) => index,
            ref other => panic!("left the grid: {other:?}"),
        };
        let rect = card(&state, focused);
        assert!(rect.y >= 120.8 - 0.01, "row {focused} hidden above");
        assert!(rect.y + rect.h <= state.scroll_bottom() + 0.01);
    }
    assert_eq!(state.focus, Target::Suggestion(0));
    assert_eq!(state.scroll, 0.);
    for _ in 0..6 {
        state.direction(Direction::Down, &controls(&state));
        let Target::Suggestion(index) = state.focus else {
            panic!("left the grid");
        };
        assert!(card(&state, index).y + card(&state, index).h <= state.scroll_bottom() + 0.01);
    }
    state.focus = Target::MoreSuggestions;
    assert!(state.activate().is_empty());
    // Back returns to the Discover button.
    state.back();
    assert_eq!(state.subpage, None);
    assert_eq!(state.focus, Target::DiscoverOpen);
}

#[test]
fn holidays_can_alternate_with_photos_or_be_hidden() {
    let mut state = State::new(Preferences {
        holiday_mode: crate::collections::HolidayMode::MixIn,
        ..Preferences::default()
    });
    let christmas = |index| Wallpaper {
        collection: Some("christmas".into()),
        ..custom(index)
    };
    state.set_wallpapers(vec![custom(1), christmas(2), christmas(3)]);
    let december = time::PrimitiveDateTime::new(
        time::Date::from_calendar_date(2026, time::Month::December, 16).unwrap(),
        time::Time::from_hms(12, 0, 0).unwrap(),
    )
    .assume_offset(time::UtcOffset::from_hms(-7, 0, 0).unwrap());
    // Photos stays the collection; Christmas mixes in and shows straight away.
    assert!(state.refresh_collection(december));
    assert_eq!(state.collection.id, crate::collections::PHOTOS);
    assert!(state.collection_due());
    assert!(state.cycle_wallpaper_at(december));
    assert_eq!(
        state.wallpaper_collection(&state.preferences.background),
        "christmas"
    );
    assert!(!state.collection_due());
    // Then every change alternates between Photos and Christmas.
    let mut seen = vec![];
    for _ in 0..6 {
        assert!(state.cycle_wallpaper_at(december));
        seen.push(
            state
                .wallpaper_collection(&state.preferences.background)
                .to_owned(),
        );
    }
    assert_eq!(
        seen,
        [
            "photos",
            "christmas",
            "photos",
            "christmas",
            "photos",
            "christmas"
        ]
    );
    // A Photos wallpaper on screen isn't "wrong" while mixing.
    assert!(state.cycle_wallpaper_at(december));
    assert!(!state.collection_due());
    // Off: no holiday, no holiday collections listed, nothing lost.
    state.preferences.holiday_mode = crate::collections::HolidayMode::Off;
    assert!(state.refresh_collection(december));
    assert_eq!(state.collection.mix, None);
    assert!(!state.collections().iter().any(|(id, _)| id == "christmas"));
    assert_eq!(state.collection_size("christmas"), 2);
    // Take over: Christmas replaces Photos.
    state.preferences.holiday_mode = crate::collections::HolidayMode::TakeOver;
    assert!(state.refresh_collection(december));
    assert_eq!(state.collection.id, "christmas");
}

#[test]
fn discover_marks_photos_already_saved_and_does_not_fetch_them_twice() {
    let mut state = ready();
    state.open(2);
    state.section = 1;
    state.unsplash_ready = true;
    let saved = Wallpaper {
        collection: Some("c:Vintage Porsche".into()),
        unsplash: Some("p2".into()),
        ..custom(1)
    };
    state.set_wallpapers(vec![saved]);
    state.focus = Target::DiscoverOpen;
    state.activate();
    let suggestion = |index: usize| crate::wallpapers::Suggestion {
        photo: crate::unsplash::Photo {
            id: format!("p{index}"),
            thumb: "https://images.unsplash.com/p".into(),
            color: "#000".into(),
            alt: String::new(),
            name: format!("Photographer {index}"),
            profile: String::new(),
            page: String::new(),
        },
        thumbnail: PathBuf::from(format!("/preview/discover/p{index}.jpg")),
    };
    state.suggestions(1, Ok((0..4).map(suggestion).collect()));
    assert_eq!(
        state.suggestion_owner("p2").as_deref(),
        Some("Vintage Porsche")
    );
    assert_eq!(state.suggestion_owner("p1"), None);
    // The tile says where it already is.
    let texts: Vec<String> = scene(&state)
        .draw
        .iter()
        .filter_map(|draw| match draw {
            Draw::Text(value, ..) => Some(value.to_string()),
            _ => None,
        })
        .collect();
    assert!(texts.iter().any(|t| t == "In Vintage Porsche"), "{texts:?}");
    // OK on it only explains; no second download.
    state.focus = Target::Suggestion(2);
    assert!(state.activate().is_empty());
    state.focus = Target::Suggestion(1);
    assert_eq!(state.activate().len(), 1);
}

#[test]
fn a_collection_made_on_the_tv_opens_its_gallery_and_can_be_removed_while_empty() {
    let mut state = ready();
    state.open(2);
    state.section = 1;
    state.unsplash_ready = true;
    state.focus = Target::WallpaperCollection;
    state.activate();
    assert_eq!(state.subpage, Some(crate::state::Subpage::Collections));
    let last = state.collections().len() + state.custom_collections().len();
    state.focus = Target::Choice(last);
    assert!(state.activate().is_empty());
    assert!(state.text_input_active());
    state.text("  Vintage   Porsche ");
    assert_eq!(state.finish_text_input(), vec![Effect::Save]);
    assert_eq!(
        state.preferences.created_collections,
        vec!["c:Vintage Porsche".to_string()]
    );
    assert_eq!(state.gallery_collection(), "c:Vintage Porsche");
    assert_eq!(state.subpage, None);
    assert_eq!(state.focus, Target::DiscoverOpen);
    assert!(
        state
            .collections()
            .iter()
            .any(|(id, size)| id == "c:Vintage Porsche" && *size == 0)
    );
    // Discover searches for the name.
    assert_eq!(
        state.activate(),
        vec![Effect::Suggest {
            query: "Vintage Porsche".into(),
            page: 1
        }]
    );
    state.back();
    // The same name again, in other case, finds it instead of making a second one.
    state.focus = Target::WallpaperCollection;
    state.activate();
    let last = state.collections().len() + state.custom_collections().len();
    state.focus = Target::Choice(last);
    state.activate();
    state.text("vintage porsche");
    state.finish_text_input();
    assert_eq!(state.preferences.created_collections.len(), 1);
    assert_eq!(state.gallery_collection(), "c:Vintage Porsche");
    // An empty name changes nothing.
    state.focus = Target::WallpaperCollection;
    state.activate();
    let last = state.collections().len() + state.custom_collections().len();
    state.focus = Target::Choice(last);
    state.activate();
    assert!(state.finish_text_input().is_empty());
    state.back();
    // Empty, so its gallery offers Remove.
    state.gallery_collection = Some("c:Vintage Porsche".into());
    assert_eq!(state.removable_collection(), Some("c:Vintage Porsche"));
    state.focus = Target::RemoveCollection;
    assert_eq!(state.activate(), vec![Effect::Save]);
    assert!(state.preferences.created_collections.is_empty());
    assert!(
        !state
            .collections()
            .iter()
            .any(|(id, _)| id == "c:Vintage Porsche")
    );
    // Once it holds a wallpaper it can't be removed from here.
    state
        .preferences
        .created_collections
        .push("c:Vintage Porsche".into());
    state.set_wallpapers(vec![Wallpaper {
        collection: Some("c:Vintage Porsche".into()),
        ..custom(1)
    }]);
    state.gallery_collection = Some("c:Vintage Porsche".into());
    assert_eq!(state.removable_collection(), None);
}
