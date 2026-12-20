## ADDED Requirements

### Requirement: Skins gallery
opendj.app SHALL list shared skins with a preview drawn from each skin's colours, its tags, author, stars and downloads, and SHALL give each skin a page with versions, comments, its base colours, its validator checks, its licence and a download. Uploads SHALL be validated on the server and SHALL need an open licence. openDJ SHALL list the gallery in Settings › Layouts › Skins, SHALL install a skin with one action, SHALL preview a skin without saving it, SHALL offer updates for installed skins, and SHALL open `opendj://skin/` links after asking.

#### Scenario: Installing from the app
- **WHEN** the DJ opens Get skins, previews Moss, then presses Get and picks it for Dark
- **THEN** Moss is saved in `Skins/`, applies to the window, and stays picked next time

#### Scenario: Installing from the website
- **WHEN** the DJ presses Open in openDJ on a skin page
- **THEN** openDJ downloads and checks the skin and asks whether to switch to it

#### Scenario: A broken upload
- **WHEN** an author uploads a skin without a licence
- **THEN** the upload shows the validator's error and the skin is not published
