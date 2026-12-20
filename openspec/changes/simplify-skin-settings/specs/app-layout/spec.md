## ADDED Requirements

### Requirement: Skin settings
Settings › Appearance SHALL have a Theme tab with only the appearance, the accent and the interface scale, and a Skins tab for skins. A skin SHALL NOT change the appearance, the interface scale, or an accent the DJ picked. Picking a skin SHALL use it in both appearances. The Skins tab SHALL show the current skin first, with Adjust skin for its color scheme, tweaks and layout options, then the DJ's skins with Load (and Uninstall for skins that didn't come with openDJ), a Get more skins panel, and the tools for making skins folded away.

#### Scenario: One skin for both appearances
- **WHEN** the DJ loads a skin with a dark and a light scheme, then switches the appearance to Light
- **THEN** the skin's light scheme shows

#### Scenario: A one-sided skin
- **WHEN** the skin in use has only a dark scheme and the DJ switches the appearance to Light
- **THEN** the skin's dark scheme keeps showing, and `opendj skin validate` warns that the skin has no light scheme

#### Scenario: Back to openDJ
- **WHEN** another skin is in use
- **THEN** openDJ is the first row of Your skins, and Load on it brings the default look back

#### Scenario: Uninstall the skin in use
- **WHEN** the DJ uninstalls the skin in use
- **THEN** openDJ's own skin loads and the skin's file goes to the Trash

#### Scenario: Load switches the layout
- **WHEN** the DJ loads a skin with layouts built on 2-Deck and 4-Deck while on 4-Deck
- **THEN** its 4-Deck layout shows
