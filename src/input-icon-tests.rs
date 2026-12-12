use super::{controls, ready, scene};
use crate::{
    i18n::Language,
    model::{INPUT_ICONS, Preferences},
    renderer::Draw,
    state::{Direction, Effect, Subpage, Target},
};
use serde_json::json;

#[test]
fn input_icon_preferences_validate_and_round_trip_without_changing_old_defaults() {
    let old: Preferences = serde_json::from_value(json!({"background": "forest"})).unwrap();
    assert!(old.input_icons.is_empty());
    let mut preferences: Preferences = serde_json::from_value(json!({
        "input_icons": {
            "com.webos.app.hdmi1": "xbox",
            "com.webos.app.hdmi2": "../../unknown",
            "bad;id": "hdmi",
            "com.webos.app.hdmi3": ""
        }
    }))
    .unwrap();
    preferences.sanitize();
    assert_eq!(preferences.input_icons.len(), 1);
    assert_eq!(preferences.input_icon("com.webos.app.hdmi1"), Some("xbox"));
    assert!(!preferences.set_input_icon("bad;id", "hdmi"));
    assert!(!preferences.set_input_icon("com.webos.app.hdmi1", "unknown"));
    assert!(!preferences.set_input_icon("com.webos.app.hdmi1", "xbox"));
    for (icon, _) in INPUT_ICONS {
        preferences.set_input_icon("com.webos.app.hdmi2", icon);
        let mut loaded: Preferences =
            serde_json::from_value(serde_json::to_value(&preferences).unwrap()).unwrap();
        loaded.sanitize();
        assert_eq!(loaded.input_icon("com.webos.app.hdmi2"), Some(icon));
        assert_eq!(loaded.input_icon("com.webos.app.hdmi1"), Some("xbox"));
    }
    assert!(preferences.set_input_icon("com.webos.app.hdmi2", ""));
    assert_eq!(preferences.input_icon("com.webos.app.hdmi2"), None);
}

#[test]
fn remote_input_icon_picker_saves_resets_and_restores_its_parent() {
    for renamed in [false, true] {
        let mut state = ready();
        let id = state.inventory.inputs[0].id.clone();
        if renamed {
            state.preferences.set_input_name(&id, "Custom name");
        }
        state.open(2);
        state.focus = Target::Widget(3);
        state.activate();
        state.focus = Target::InputMode(id.clone());
        state.activate();
        state.direction(Direction::Down, &controls(&state));
        assert_eq!(state.focus, Target::InputRename);
        state.direction(Direction::Down, &controls(&state));
        if renamed {
            assert_eq!(state.focus, Target::InputNameReset);
            state.direction(Direction::Down, &controls(&state));
        }
        assert_eq!(state.focus, Target::InputIcon);
        state.activate();
        assert_eq!(state.subpage, Some(Subpage::InputIcons(id.clone())));
        assert_eq!(state.focus, Target::Choice(0));
        assert_eq!(
            controls(&state)
                .iter()
                .filter(|c| matches!(c.target, Target::Choice(_)))
                .count(),
            INPUT_ICONS.len() + 1
        );
        for index in 1..=INPUT_ICONS.len() {
            state.direction(Direction::Down, &controls(&state));
            assert_eq!(state.focus, Target::Choice(index));
        }
        state.reveal_focus(&controls(&state));
        let selected = controls(&state)
            .into_iter()
            .find(|c| c.target == state.focus)
            .unwrap();
        assert!(selected.rect.y + selected.rect.h <= 1080.);
        assert!(state.scroll > 0.);
        assert_eq!(state.activate(), vec![Effect::Save]);
        assert_eq!(state.preferences.input_icon(&id), Some("xbox"));
        assert_eq!(state.subpage, Some(Subpage::Input(id.clone())));
        assert_eq!(state.focus, Target::InputIcon);
        state.activate();
        assert_eq!(state.focus, Target::Choice(INPUT_ICONS.len()));
        assert!(state.back().is_empty());
        assert_eq!(state.focus, Target::InputIcon);
        assert_eq!(state.preferences.input_icon(&id), Some("xbox"));
        state.activate();
        state.pointer_focus(Target::Choice(0));
        assert_eq!(state.activate(), vec![Effect::Save]);
        assert_eq!(state.preferences.input_icon(&id), None);
        assert_eq!(state.focus, Target::InputIcon);
        state.back();
        assert_eq!(state.subpage, Some(Subpage::Inputs));
        assert_eq!(state.focus, Target::InputMode(id));
    }
}

#[test]
fn input_icon_overrides_render_on_home_and_settings_and_automatic_restores_detection() {
    let mut state = ready();
    let id = state.inventory.inputs[0].id.clone();
    let has_icon = |state: &crate::state::State, icon: &str| {
        scene(state).draw.iter().any(|d| matches!(d, Draw::TintedImage(path, ..) if path.ends_with(&format!("ui-icons/input-{icon}.lvec"))))
    };
    assert!(has_icon(&state, "playstation"));
    state.preferences.set_input_icon(&id, "xbox");
    state.preferences.set_input_name(&id, "PS5");
    assert!(has_icon(&state, "xbox"));
    assert!(!has_icon(&state, "playstation"));
    let mut inputs = state.inventory.inputs.clone();
    inputs[0].title = "Nintendo Switch".into();
    state.set_inputs(inputs);
    assert!(has_icon(&state, "xbox"));
    state.open(2);
    state.focus = Target::Widget(3);
    state.activate();
    assert!(has_icon(&state, "xbox"));
    state.preferences.set_input_icon(&id, "");
    assert!(has_icon(&state, "playstation"));
    state.preferences.set_input_name(&id, "");
    assert!(has_icon(&state, "switch"));
}

#[test]
fn input_icon_picker_covers_bundled_assets_and_every_language() {
    let available: std::collections::BTreeSet<_> = std::fs::read_dir("assets/ui-icons")
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter_map(|name| {
            name.strip_prefix("input-")
                .and_then(|name| name.strip_suffix(".svg"))
                .map(str::to_owned)
        })
        .collect();
    assert_eq!(
        available,
        INPUT_ICONS
            .iter()
            .map(|(icon, _)| icon.to_string())
            .collect()
    );
    let messages: serde_json::Value =
        serde_json::from_str(include_str!("../assets/messages.json")).unwrap();
    let mut state = ready();
    state.open(2);
    state.focus = Target::Widget(3);
    state.activate();
    state.focus = Target::InputMode(state.inventory.inputs[0].id.clone());
    state.activate();
    state.focus = Target::InputIcon;
    state.activate();
    for language in Language::ALL {
        state.preferences.language = language;
        for key in ["inputIcon", "inputIconAutomatic"]
            .into_iter()
            .chain(INPUT_ICONS.iter().map(|(_, key)| *key))
        {
            assert!(
                messages[key][language.code()]
                    .as_str()
                    .is_some_and(|value| !value.is_empty())
            );
        }
        let rendered = scene(&state);
        for (icon, key) in INPUT_ICONS {
            assert!(
                rendered
                    .draw
                    .iter()
                    .any(|d| matches!(d, Draw::Text(value, ..) if value == language.t(key)))
            );
            assert!(rendered.draw.iter().any(|d| matches!(d, Draw::TintedImage(path, ..) if path.ends_with(&format!("ui-icons/input-{icon}.lvec")))));
        }
    }
    state.set_inputs(vec![]);
    assert_eq!(state.subpage, Some(Subpage::Inputs));
    assert_eq!(state.focus, Target::Sidebar(crate::state::WIDGETS_SECTION));
}

/// HDMI 2 as the TV reported it with a PS5 playing through a Sony receiver (2026-12-12).
fn receiver_with_ps5(ps5_power: &str) -> serde_json::Value {
    json!({
        "spdProductDescription": "PS5", "spdSourceDeviceInfo": "GAME", "spdVendorName": "SCEI",
        "hdmiPlugIn": true, "connected": true, "label": "STR-DN1080", "hdmiSignalExist": true,
        "id": "HDMI_2", "port": 2, "appId": "com.webos.app.hdmi2",
        "subList": [
            {"cecpDevType": 3, "depth": 1, "id": "SIMPLINK", "portId": 2, "physicalAddress": 8192,
             "cecPower": "On", "uniqueId": 3, "osdName": "STR-DN1080"},
            {"cecpDevType": 4, "depth": 2, "id": "SIMPLINK", "portId": 2, "physicalAddress": 9216,
             "cecPower": ps5_power, "uniqueId": 4, "osdName": "PlayStation 5"},
            {"cecpDevType": 5, "depth": 1, "id": "SIMPLINK", "portId": 2, "physicalAddress": 8192,
             "cecPower": "On", "uniqueId": 5, "osdName": "STR-DN1080"}
        ]
    })
}

fn parse(entry: serde_json::Value) -> crate::model::Input {
    crate::platform::normalize_inputs(&json!([entry]))
        .unwrap()
        .remove(0)
}

#[test]
fn a_console_behind_a_receiver_names_the_input_and_picks_its_logo_only_while_it_is_on() {
    let language = Language::En;
    let mut preferences = Preferences::default();
    let ps5 = parse(receiver_with_ps5("On"));
    assert_eq!(ps5.device.as_deref(), Some("PS5"));
    assert_eq!(preferences.input_title(&ps5), "PS5");
    assert_eq!(preferences.input_icon_shown(&ps5), "playstation");
    assert_eq!(
        crate::view::input_status(&ps5, preferences.input_title(&ps5), language),
        "STR-DN1080 · HDMI 2 · Connected"
    );

    // Rest mode: the TV still tags the picture "PS5", but HDMI-CEC says it is not on.
    let resting = parse(receiver_with_ps5("Standby"));
    assert_eq!(resting.device, None);
    assert_eq!(preferences.input_title(&resting), "HDMI 2");
    assert_eq!(preferences.input_icon_shown(&resting), "hdmi");
    assert_eq!(
        crate::view::input_status(&resting, preferences.input_title(&resting), language),
        "STR-DN1080 · Connected"
    );

    // No picture, or no tag: nothing is named.
    let mut dark = receiver_with_ps5("On");
    dark["hdmiSignalExist"] = json!(false);
    assert_eq!(parse(dark).device, None);
    for blank in [json!(null), json!(""), json!("  \u{7}")] {
        let mut untagged = receiver_with_ps5("On");
        untagged["spdProductDescription"] = blank;
        assert_eq!(parse(untagged).device, None);
    }

    // A device without HDMI-CEC is trusted from its picture alone.
    let mut direct = receiver_with_ps5("Standby");
    direct["subList"] = json!([]);
    assert_eq!(parse(direct).device.as_deref(), Some("PS5"));
    let mut shield = receiver_with_ps5("On");
    shield["spdProductDescription"] = json!("SHIELD");
    shield["subList"][1]["osdName"] = json!("NVIDIA SHIELD");
    shield["subList"][1]["cecPower"] = json!("Standby");
    assert_eq!(parse(shield).device, None);

    // The receiver's own menu names the receiver once, not twice.
    let mut menu = receiver_with_ps5("Standby");
    menu["spdProductDescription"] = json!("STR-DN1080");
    let menu = parse(menu);
    assert_eq!(preferences.input_title(&menu), "STR-DN1080");
    assert_eq!(
        crate::view::input_status(&menu, preferences.input_title(&menu), language),
        "HDMI 2 · Connected"
    );

    // Your own name and your own icon still win.
    preferences.set_input_name(&ps5.id, "Sony");
    assert_eq!(preferences.input_title(&ps5), "Sony");
    assert_eq!(preferences.input_icon_shown(&ps5), "playstation");
    assert_eq!(
        crate::view::input_status(&ps5, preferences.input_title(&ps5), language),
        "STR-DN1080 · HDMI 2 · Connected"
    );
    preferences.set_input_name(&ps5.id, "Xbox");
    assert_eq!(preferences.input_icon_shown(&ps5), "xbox");
    preferences.set_input_name(&ps5.id, "");
    preferences.set_input_icon(&ps5.id, "console");
    assert_eq!(preferences.input_icon_shown(&ps5), "console");
}

#[test]
fn home_follows_the_console_on_and_off_without_a_reload() {
    let mut state = ready();
    let has = |state: &crate::state::State, name: &str, icon: &str| {
        let scene = scene(state);
        scene
            .draw
            .iter()
            .any(|d| matches!(d, Draw::Text(text, ..) if text == name))
            && scene.draw.iter().any(|d| matches!(d, Draw::TintedImage(path, ..) if path.ends_with(&format!("ui-icons/input-{icon}.lvec"))))
    };
    let mut inputs = state.inventory.inputs.clone();
    inputs[1] = parse(receiver_with_ps5("On"));
    state.set_inputs(inputs.clone());
    assert!(has(&state, "PS5", "playstation"));
    assert!(has(
        &state,
        "STR-DN1080 · HDMI 2 · Connected",
        "playstation"
    ));
    inputs[1] = parse(receiver_with_ps5("Standby"));
    state.set_inputs(inputs);
    assert!(has(&state, "HDMI 2", "hdmi"));
    assert!(!has(&state, "PS5", "playstation"));
}
