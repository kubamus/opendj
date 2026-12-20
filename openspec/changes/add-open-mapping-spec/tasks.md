# Tasks

## 0. Decisions

- [x] 0.1 Confirm name, licences (spec/schema CC0, `opendj-mapping` MIT OR Apache-2.0) and where the spec is published

## 1. Spec and schema

- [x] 1.1 Spec text for version 2: device files, mapping files, user overrides, control-name vocabulary, modifiers, conditions, lights, scripts, version rules
- [x] 1.2 JSON Schemas for device and mapping files, with example files that validate in CI
- [x] 1.3 How version 1 and Mixxx files read as version 2

## 2. Reference crate

- [x] 2.1 `opendj-mapping` crate: types, v1/v2/Mixxx readers, v2/Mixxx writers, validation, override merge, with tests
- [x] 2.2 openDJ loads mappings through `opendj-mapping`; bundled and own mappings behave the same

## 3. Modifiers and conditions

- [x] 3.1 Typed modifiers (hold, toggle, latch, cycle, radio, timed, chord) in the controller runtime
- [x] 3.2 Conditions on modifiers and app state for rows and lights; layer inheritance
- [x] 3.3 Map MIDI table and Controller Editor show and edit modifiers and conditions

## 4. Device files

- [x] 4.1 Generate device files for bundled controllers from the layout drawings and mappings
- [x] 4.2 Check the DDJ-FLX4, Xone K2 and Midi Fighter Twister by hand; port their openDJ mappings to version 2

## 5. Conversion tools

- [x] 5.1 `opendj mapping convert` (VirtualDJ, Traktor, rekordbox, djay Pro, Mixxx, v1 in; v2 and Mixxx out) with a report of what didn't convert
- [x] 5.2 `opendj mapping validate`
- [x] 5.3 `opendj mapping test` with recorded MIDI

## 6. Publish

- [x] 6.1 Spec pages and schema URLs on opendj.app; changelog
- [x] 6.2 Mapping author guide updated (`dev/controller-mappings.md`), with an AGENTS.md section for AI tools
- [x] 6.3 Community directory on opendj.app (see add-mapping-directory)
