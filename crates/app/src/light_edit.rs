//! The light popover's state, shared by Map mode's table and the
//! Controller Editor's: what a light follows (the control's own function or
//! a level meter) and its colour from the controller's palette.

use opendj_controllers::format::{Light, OpenDjMapping};
use opendj_controllers::lights::{self, Follow, Palette};
use opendj_controllers::probe::MessageKey;
use opendj_i18n::tr_static;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::{AppWindow, LightEdit};

/// The meters a light can follow, as the popover names them.
const SOURCES: [(&str, &str); 5] = [
    (tr_static!("Deck 1"), "[Channel1]"),
    (tr_static!("Deck 2"), "[Channel2]"),
    (tr_static!("Deck 3"), "[Channel3]"),
    (tr_static!("Deck 4"), "[Channel4]"),
    (tr_static!("Main"), "[Main]"),
];
/// The levels a meter light comes on above.
const LEVELS: [(&str, f64); 7] = [
    ("10%", 0.1),
    ("25%", 0.25),
    ("35%", 0.35),
    ("50%", 0.5),
    ("75%", 0.75),
    ("90%", 0.9),
    ("95%", 0.95),
];

/// The light on a control's message in `own`, else in the base mapping
/// `base`, for its colours.
pub fn light_at<'a>(
    own: Option<&'a OpenDjMapping>,
    base: Option<&'a OpenDjMapping>,
    key: MessageKey,
) -> Option<&'a Light> {
    let k = (opendj_controllers::edit::light_status(key.0), key.1);
    own.into_iter()
        .chain(base)
        .flat_map(|m| m.lights.iter())
        .find(|l| l.midi.key() == k)
}

/// Opens the popover for a control: `label` names it, `palette` gives the
/// colours, `has_function` whether "Its function" can be picked.
pub fn open(app: &AppWindow, for_map: bool, label: &str, palette: &Palette, has_function: bool) {
    let g = app.global::<LightEdit>();
    let names: Vec<SharedString> = palette.colors.iter().map(|(n, _)| n.into()).collect();
    g.set_colors(ModelRc::new(VecModel::from(names)));
    g.set_color(
        palette
            .colors
            .first()
            .map(|(n, _)| n.as_str())
            .unwrap_or("")
            .into(),
    );
    g.set_sources(ModelRc::new(VecModel::from(
        SOURCES
            .iter()
            .map(|s| SharedString::from(opendj_i18n::translate(s.0)))
            .collect::<Vec<_>>(),
    )));
    g.set_levels(ModelRc::new(VecModel::from(
        LEVELS
            .iter()
            .map(|l| SharedString::from(l.0))
            .collect::<Vec<_>>(),
    )));
    if g.get_level() < 0 || g.get_level() as usize >= LEVELS.len() {
        g.set_level(4);
    }
    g.set_has_function(has_function);
    g.set_follow(if has_function { 0 } else { 1 });
    g.set_control(label.into());
    g.set_for_map(for_map);
    g.set_open(true);
}

/// What the popover asks for: the light's follow and colour, for a control
/// whose own function is `control`.
pub fn chosen(app: &AppWindow, control: Option<String>) -> Option<(Follow, Option<String>)> {
    let g = app.global::<LightEdit>();
    let follow = if g.get_follow() == 0 {
        Follow::Control(control?)
    } else {
        let (_, group) = SOURCES[(g.get_source().max(0) as usize).min(SOURCES.len() - 1)];
        let (_, level) = LEVELS[(g.get_level().max(0) as usize).min(LEVELS.len() - 1)];
        Follow::Meter {
            group: group.to_string(),
            level,
        }
    };
    let color = g.get_color().to_string();
    Some((follow, (!color.is_empty()).then_some(color)))
}

/// The palette for a control of the mapping `file`.
pub fn palette_for(
    file: &str,
    own: Option<&OpenDjMapping>,
    base: Option<&OpenDjMapping>,
    key: MessageKey,
) -> Palette {
    lights::palette(file, light_at(own, base, key))
}
