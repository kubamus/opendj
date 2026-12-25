## ADDED Requirements

### Requirement: Interface language
openDJ SHALL show its interface in the language picked in Settings › Appearance › Theme › Language, which SHALL offer System, English and every language bundled with the app under that language's own name. System SHALL follow the operating system's language and SHALL fall back to English when that language is not bundled. A line with no translation SHALL show in English. Changing the language SHALL change the screens without a restart, and the choice SHALL be saved. Words DJs use in English, and the names of controllers, effects, plugins and mapping controls, SHALL NOT be translated. Logs, the command line and the MCP server SHALL stay in English.

#### Scenario: Spanish system
- **WHEN** the DJ opens openDJ for the first time on a computer set to Spanish
- **THEN** the screens, menus and status lines show in Spanish, and CUE, SYNC and BPM read as before

#### Scenario: Picking a language
- **WHEN** the DJ picks English in Settings › Appearance › Theme › Language on that computer
- **THEN** the screens switch to English at once and openDJ opens in English next time

#### Scenario: A line not yet translated
- **WHEN** a label added in a new version has no Spanish translation yet
- **THEN** that label shows in English and everything around it stays Spanish

#### Scenario: A language openDJ does not have
- **WHEN** the system language has no translation bundled
- **THEN** openDJ shows in English

### Requirement: Translation files
Each language SHALL be one gettext `.po` file in the repository, holding both the screens' text and the text made in Rust, with a template generated from the source. Adding a language SHALL need no code change: a new language folder SHALL appear in Settings, marked as partial while under 80% of its lines are translated. The build SHALL fail when a `.po` file does not parse or a translation's placeholders differ from its English line, and SHALL NOT fail because a line is untranslated.

#### Scenario: A new language
- **WHEN** a contributor copies the template to a new language folder, translates half of it and builds
- **THEN** the language shows in Settings under its own name with "(partial)", and its untranslated lines show in English

#### Scenario: A broken placeholder
- **WHEN** a translation of "{} tracks analysed" leaves out the `{}`
- **THEN** the translation check names the file and line and fails

### Requirement: Fit
A translated interface SHALL keep every control at its English size: a label that does not fit SHALL get a shorter translation or a tooltip, not a smaller font. A pseudo-language about 30% longer than English SHALL be available to builds for finding labels that clip.

#### Scenario: A long word
- **WHEN** a Spanish label is wider than its button at 1280x720
- **THEN** the translation is shortened and the full wording is in the tooltip
