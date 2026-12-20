# Tasks

## 0. Decisions

- [x] 0.1 Confirm GitHub sign-in, GPL-2.0-or-later for submissions, script review and the rating model

## 1. Backend

- [x] 1.1 D1 tables, R2 bucket and API Functions (list, get, submit, rate, works-for-me, comment, flag, moderate) with GitHub sign-in
- [x] 1.2 Validation in the submit Function with `opendj-mapping` built to WebAssembly; report shown before publishing
- [x] 1.3 Turnstile and per-user limits

## 2. Pages

- [x] 2.1 Gear page tiles show community counts and ratings, a "Has community mappings" filter, and a `/gear/<controller>/` page with official and community mappings
- [x] 2.2 Mapping page: description, diff against the official mapping, picture with changed controls, ratings, reports, comments, download
- [x] 2.3 Submit, new-version and Make an edit pages (drafts private, release notes per version, based-on link)
- [x] 2.4 Trending, Top rated, Most downloaded and Recent tabs; author pages; follow a mapping; possibly-out-of-date mark

## 3. Moderation

- [x] 3.1 Maintainer queue: scripts to review, flagged items, hide and restore
- [x] 3.2 Promote to official: opens a pull request to `res/controllers` crediting the author

## 4. App and docs

- [x] 4.1 Settings › Controllers links each controller to its directory page
- [x] 4.2 Privacy page and mapping author guide updated
