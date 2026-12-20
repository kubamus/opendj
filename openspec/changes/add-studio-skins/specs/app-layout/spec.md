## ADDED Requirements

### Requirement: Studio skins
openDJ Studio SHALL load skins with `app = "studio"` from the same `Skins/` folder in the same format as openDJ's, with a token table of its own. A Studio scheme MAY set the same base colours as an openDJ scheme, and every other Studio colour SHALL follow from them. Studio SHALL offer each Studio skin and scheme found next to its built-in look, SHALL save the choice, and SHALL apply a changed skin when its window regains focus. `opendj skin validate` SHALL check a Studio skin against Studio's tokens. openDJ SHALL NOT list Studio skins and Studio SHALL NOT list openDJ skins. Studio skins SHALL NOT run code.

#### Scenario: A Studio skin
- **WHEN** the user puts a skin with `app = "studio"` and a scheme setting the background, panel, text and accent in `Skins/`, then picks it in Studio's File › Skin menu
- **THEN** the track list, clip slots, arrangement and piano roll take the new colours, and Studio opens in that skin next time

#### Scenario: Skins for the other app
- **WHEN** `Skins/` holds both an openDJ skin and a Studio skin
- **THEN** openDJ's Settings list only the openDJ skin and Studio's Skin menu lists only the Studio skin
