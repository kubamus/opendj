# opendj.app

The openDJ website: a static landing page, a tutorials page, release pages
and the docs, which are a [Starlight](https://starlight.astro.build) site in
`docs/` (Node 22 or newer).

## Preview

```sh
./build.sh                       # builds everything into dist/
python3 -m http.server -d dist   # then open http://localhost:8000
```

For the docs alone, `cd docs && npm install && npm run dev` reloads as you
edit (without the site's fonts, which live in `assets/`).

## Pages and shared parts

Every site page carries the same top bar and footer, kept once in
`partials/header.html` and `partials/footer.html`. After changing either, run
`python3 tools/partials.py` to copy them into every page (CI fails with
`--check` if a page is out of date; the build also applies them to `dist/`).
New pages use `site.css` (the 2026-12 look) on top of `style.css`.

- `/` home, `/download/` (Stable, Nightly and Previous lanes; old `/#download`
  links redirect there), `/faq/` (Questions), `/community/`, `/make/` (customize
  openDJ and build your own app), `/apps/` (open-source music apps).
- The apps directory's data is `apps/apps.json`; `tools/apps.py` writes the
  cards into `apps/index.html` (run it after editing the JSON; the build runs
  it too). Give an app a `github` repository (`owner/name`) and the build
  shows its GitHub stars, read from GitHub's API at build time.
- The docs draw the same top bar themselves (`docs/src/components/Header.astro`)
  from `docs/src/site-nav.json`, which `tools/partials.py` writes from the
  header partial.
- `/llms.txt` and `/llms-full.txt` (for AI tools) are written at build time by
  `tools/llms.py` from the docs and the Make and FAQ pages.

## Docs

Pages are Markdown files in `docs/src/content/docs/`, served at
`/docs/<path>.html` (the addresses the app's tutorials link to). Each starts
with a `title:` front matter instead of a `#` heading. Link to other pages by
file, `[Looping](looping.md#loop-rolls)`: `docs/plugins/md-links.mjs` turns
that into the page's address, and the build fails on a link to a page or
heading that doesn't exist. Screenshots go in `docs/src/content/docs/images/`
and are linked relatively; the build converts them to WebP. The sidebar is
listed in `docs/astro.config.mjs`, so add new pages there. The look (Electric
Lilac, Inter Tabular, Zen Dots) is in `docs/src/styles/opendj.css`, and
`docs/src/components/SiteTitle.astro` puts the openDJ logo, linking home, in
the header. Old addresses that moved are listed under `redirects` in the
config.

## Deploy (Cloudflare Pages, free plan)

Connect the repository in Cloudflare Pages with:

| Setting | Value |
|---|---|
| Production branch | `main` |
| Framework preset | None |
| Root directory | `website` |
| Build command | `./build.sh` |
| Build output directory | `dist` |

`build.sh` installs the docs' packages with `npm ci` and builds them; the
build image picks Node from `.node-version`. Add
`opendj.app` under the project's Custom domains. `_headers` sets caching and
security headers, and `404.html` is the not-found page.

The Download buttons (on `/download/`) link to the latest GitHub release; `main.js` swaps in the
direct file links from GitHub's API when it can. Below them, the Nightly lane
reads the `nightly` pre-release (named after the next version, shown as
"0.9.0 Alpha") and Previous versions lists the older stable releases.

## Release pages

`releases/` holds a page per version for people who use openDJ (what's new,
one section per area with a screenshot), and `releases/index.html` lists them.
The technical changelog stays on GitHub. For a new version, copy the last
page to `releases/<major.minor>/index.html`, put its screenshots (WebP) in
`assets/releases/<major.minor>/`, write a short section per area from the
GitHub release notes, and add it at the top of `releases/index.html`.

## Mixcloud sign-in

`functions/mixcloud/` holds two Cloudflare Pages Functions that let the app
sign DJs in to their own Mixcloud accounts without shipping the app's client
secret: `/mixcloud/login` sends the DJ to Mixcloud, `/mixcloud/callback`
swaps the code for a token and hands it to the app on `127.0.0.1`. They need
two variables in the Pages project (Settings › Variables and Secrets, for
Production):

| Variable | Value |
|---|---|
| `MIXCLOUD_CLIENT_ID` | the client id of the openDJ app on mixcloud.com/developers |
| `MIXCLOUD_CLIENT_SECRET` | its client secret (type: Secret) |

Register the app at https://www.mixcloud.com/developers/create/ with the
redirect URI `https://opendj.app/mixcloud/callback`. Until the variables are
set, the sign-in pages say it isn't set up yet.

## Usage stats

`functions/api/usage.js` takes openDJ's weekly usage stats
(`crates/app/src/usage.rs`, described on `/privacy/`), checks every field
against `functions/api/_schema.js` and stores them by week; `/api/stats`
gives the public totals that `/stats/` draws. No IP address or header is
kept. They need a D1 database bound to the Pages project:

1. `npx wrangler d1 create opendj-usage`
2. `npx wrangler d1 execute opendj-usage --remote --file=usage-schema.sql`
3. In the Pages project, Settings › Bindings › D1 database: variable name
   `USAGE_DB`, database `opendj-usage`, for Production.
4. Redeploy (Deployments › latest › Retry deployment): a binding only
   reaches Functions from the next deployment. `/api/stats` then answers
   `{"ready":true,...}` instead of `{"ready":false}`.

Without wrangler, steps 1 and 2 are Storage & databases › D1 › Create
database, then its Console tab with `usage-schema.sql` pasted in.

Until it is bound, payloads are checked and dropped, and `/stats/` says
there are no stats yet. A field the app starts sending must be added to
`_schema.js` first, or those payloads are turned away.

## Community mapping directory

The Functions in `functions/api/mappings/`, `functions/api/{flag,moderate,me}.js`
and `functions/auth/` run the community mapping directory on the Gear page
(openspec change `add-mapping-directory`). Every upload is checked by
`opendj-mapping` built to WebAssembly (`crates/mapping-wasm`), the same
reader and validator as `opendj mapping validate`, against the device files
`build.sh` copies to `/gear/devices/`. After changing `crates/mapping`,
rebuild it from the repository root with `scripts/build_mapping_wasm.sh`
(CI fails when the committed module is out of date). Tests:
`node --test website/tests/*.test.mjs`.

To turn it on:

1. `npx wrangler d1 create opendj-mappings`, then
   `npx wrangler d1 execute opendj-mappings --remote --file=mappings-schema.sql`.
2. `npx wrangler r2 bucket create opendj-mappings`.
3. In the Pages project, Settings › Bindings: D1 database `MAPPINGS_DB`
   (opendj-mappings), R2 bucket `MAPPING_FILES` (opendj-mappings).
4. A GitHub OAuth app (Settings › Developer settings › OAuth Apps) with the
   callback URL `https://opendj.app/auth/github/callback`, and a Turnstile
   widget for opendj.app.
5. Variables (secrets encrypted): `GITHUB_CLIENT_ID`, `GITHUB_CLIENT_SECRET`,
   `SESSION_SECRET` (32+ random characters), `TURNSTILE_SITE_KEY`,
   `TURNSTILE_SECRET`, and
   `MAPPING_MAINTAINERS` (GitHub logins who moderate, comma-separated).
   For **Promote to official**, `GITHUB_PROMOTE_TOKEN`: a fine-grained token
   with Contents and Pull requests write on the repository.

The pages are static: `gear/controller.html` (`/gear/<controller>/`),
`gear/mapping.html` (`/gear/<controller>/<id>/`), `gear/submit.html`,
`gear/people.html` (`/gear/by/<login>/`, `/gear/me/`) and
`gear/moderate.html`, served for those addresses by `_redirects` and filled
in by `gear/community.js`. `tools/gear.py` adds each entry's `slug`, copies
the official mapping files and Controller Editor layouts to
`/gear/official/` and `/gear/layouts/` (for a mapping's "What it changes"
list and picture), and writes `/gear/version.json`.

Until they are set, the API answers that the directory isn't set up yet.

## Controller pages

`tools/controllers.py` writes a docs page for every mapping in
`res/controllers` whenever Astro loads `docs/astro.config.mjs`, so every
`astro build` and `astro dev` has them, plus the controllers' index page and `docs/src/controllers.json`,
their sidebar entries. Hand-written guides in `docs/controller-guides/` go at
the top of their controller's page, and the controllers in
`crates/controllers/support.json` get a Beta or Supported badge. Lines that
drive a control openDJ doesn't have yet are marked using
`docs/supported-controls.txt`. `cargo test` fails when that list is
out of date; regenerate it from the repository root with:

```sh
cargo run -q -p opendj -- --list-controls > website/docs/supported-controls.txt
```

Every controller with a picture in the Controller Editor
(`crates/controllers/layouts/`) gets that picture on its page, with a number
on each control and a short table of what each number does, with and without
SHIFT. The text comes from what the Controller Editor shows for the mapping,
saved in `docs/figures/functions/`. After changing a mapping or a layout,
regenerate it from the repository root with:

```sh
cargo run -q -p opendj-controllers --example docs_controls -- website/docs/figures/functions
```
