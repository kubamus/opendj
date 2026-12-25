//! Settings › Controllers: the connected controllers and their mappings.

use super::*;
use opendj_controllers::browse::Category;
use opendj_i18n::{tr, tr_str};

impl Prefs {
    /// Settings › Controllers: the controllers plugged in, in a card for
    /// each kind (Decks, Keys, Pads, …), then reconnecting and adding
    /// mappings.
    pub(super) fn controller_items(&mut self) -> Vec<PrefItem> {
        let Some(c) = &self.controllers else {
            return vec![item(
                "",
                NOTE,
                "",
                &tr!("Controller mappings were not found, so MIDI controllers are off."),
            )];
        };
        self.ports = c.ports();
        let mappings = c.mappings();
        // Every controller plugged in, the computer's own ports (macOS's
        // Network Session) last.
        let mut ports: Vec<&Port> = self.ports.iter().collect();
        ports.sort_by_key(|p| is_system_port(&p.name));
        let quick = quick_maps();
        let open = self.open_controller.clone();
        let mut kinds: Vec<(Category, Vec<PrefItem>)> = ports
            .iter()
            .map(|port| {
                let choice = c.choice(&port.name);
                let matched = c.auto_mapping(&port.name);
                let mut choices = vec![match &matched {
                    Some(n) => tr!("Automatic · {}", n),
                    None => tr!("Automatic · none found"),
                }];
                // An HID controller runs its HID mapping or nothing: MIDI
                // mappings and Quick map don't apply to it.
                if !port.hid {
                    // No mapping: it plays instruments.
                    choices.push(tr!("Play instruments"));
                    choices.extend(mappings.iter().map(|(n, _)| n.clone()));
                    // Then the ones made with Quick map.
                    choices.extend(quick.iter().map(|m| m.name.clone()));
                    // Last, the controller's page of community mappings
                    // on opendj.app (opens the browser; picks nothing).
                    if edit_file(c, port).is_some() {
                        choices.push(tr!("Community mappings…"));
                    }
                }
                let chosen = match &choice {
                    MappingChoice::Auto | MappingChoice::Off => 0,
                    MappingChoice::Instrument => 1,
                    MappingChoice::File(f) => mappings
                        .iter()
                        .position(|(_, m)| m == f)
                        .map_or(0, |i| i + 2),
                    MappingChoice::Own(p) => quick
                        .iter()
                        .position(|m| p.file_stem().is_some_and(|s| *s == *m.id))
                        .map_or(0, |i| i + 2 + mappings.len()),
                };
                let on = choice != MappingChoice::Off;
                // Its second line only says it's connected (with a green
                // light), or what stops it from working.
                let detail = port
                    .problem
                    .clone()
                    .unwrap_or_else(|| tr_str!("Connected").to_string());
                // Which deck it plays: Auto follows the instrument for
                // devices that play instruments, as mapped for the rest.
                let deck = routing::deck_choice(&port.name);
                let deck_choices = vec![
                    if port.keys {
                        tr!("Auto · Follow")
                    } else {
                        tr!("Auto · Mapped")
                    },
                    tr!("As mapped"),
                    tr!("Follow instrument"),
                    tr!("Deck 1"),
                    tr!("Deck 2"),
                    tr!("Deck 3"),
                    tr!("Deck 4"),
                ];
                let deck_chosen = match deck {
                    DeckChoice::Auto => 0,
                    DeckChoice::Mapped => 1,
                    DeckChoice::Follow => 2,
                    DeckChoice::Deck(d) => 2 + d as i32,
                };
                // The cog opens the Controller Editor on the mapping it
                // uses, or without one, the mapping wizard.
                let editable = edit_file(c, port).is_some() && on;
                let action = match (editable, &port.mapping_file) {
                    (true, _) => "Edit",
                    (false, None) if on && !port.hid => "Map it",
                    _ => "",
                };
                let id = format!("controller:{}", port.name);
                let is_open = open.as_deref() == Some(port.name.as_str());
                let mut rows = vec![PrefItem {
                    value: if is_open {
                        tr_str!("Done")
                    } else {
                        tr_str!("Configure")
                    }
                    .into(),
                    ..item(&id, CONTROLLER, short_port_name(&port.name), &detail)
                }];
                // Configure: its switch, mapping, deck and editor, under it.
                if is_open {
                    rows.push(switch(
                        &id,
                        &tr!("On"),
                        &tr!("Off stops openDJ listening to it."),
                        on,
                    ));
                    rows.push(PrefItem {
                        choices: strings(&choices),
                        chosen: chosen as i32,
                        ..item(&id, MENU, &tr!("Mapping"), "")
                    });
                    rows.push(PrefItem {
                        choices: strings(&deck_choices),
                        chosen: deck_chosen,
                        ..item(&format!("{id}#deck"), MENU, &tr!("Deck"), "")
                    });
                    match action {
                        "Edit" => rows.push(PrefItem {
                            action: tr!("Edit…").into(),
                            ..item(&format!("{id}#edit"), BUTTON, &tr!("Mapping editor"), "")
                        }),
                        "Map it" => rows.push(PrefItem {
                            action: tr!("Map it…").into(),
                            ..item(&format!("{id}#quick"), BUTTON, &tr!("Quick map"), "")
                        }),
                        _ => {}
                    }
                }
                (port.category, rows)
            })
            .collect();
        // A card for each kind, in the kinds' order; within a kind, as
        // plugged in (the computer's own ports last).
        kinds.sort_by_key(|(k, _)| Category::ALL.iter().position(|c| c == k));
        let mut items: Vec<PrefItem> = Vec::new();
        let mut last = None;
        for (kind, rows) in kinds {
            if last != Some(kind) {
                items.push(item("", HEADING, kind.label(), ""));
                last = Some(kind);
            }
            items.extend(rows);
        }
        let none = items.is_empty();
        if none {
            items.push(item(
                "",
                NOTE,
                &tr!("No controllers"),
                &tr!(
                    "Plug in a MIDI or HID controller and it shows up here within a second or so."
                ),
            ));
        }
        if !none {
            items.push(item("", HEADING, &tr!("More"), ""));
        }
        // When one doesn't show up or stops answering (after the computer
        // slept, or a hub was unplugged): close them all and connect again.
        items.push(PrefItem {
            action: tr!("Refresh").into(),
            ..item(
                "controllers_refresh",
                BUTTON,
                &tr!("Reconnect controllers"),
                &tr!("When a controller is missing or stops answering."),
            )
        });
        // A mapping downloaded from opendj.app (openDJ Lite ships only
        // openDJ's own): the DJ picks the file, openDJ never fetches one.
        let detail = if self.mapping_note.is_empty() {
            opendj_i18n::tr_str!("A mapping's zip from its controller page on opendj.app.")
        } else {
            self.mapping_note.as_str()
        };
        items.push(PrefItem {
            action: tr!("Add…").into(),
            ..item(
                "controllers_add_mapping",
                BUTTON,
                &tr!("Add mapping from file"),
                detail,
            )
        });
        items.push(PrefItem {
            action: tr!("Open").into(),
            ..item(
                "controllers_find",
                BUTTON,
                &tr!("Find your controller"),
                &tr!("Every mapping, with what it does, on opendj.app."),
            )
        });
        items
    }
}
