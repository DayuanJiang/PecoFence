# Product website

The product page at <https://pecofence.jiang.jp> is a static site generated from
`site/` and published with Cloudflare Pages. It needs no Node toolchain: the build is
`scripts/build-site.py` and the standard library.

## Layout

| Path | Purpose |
|---|---|
| `site/template.html` | One HTML template rendered once per language |
| `site/404.html` | The "page not found" page, rendered once per language |
| `site/partials/header.html`, `footer.html` | The header (manual and GitHub links, language picker, download button) and footer, shared by the home page and the manual |
| `site/assets/base.css` | Tokens, header and footer styles, shared by the home page and the manual |
| `site/assets/site.css`, `site.js`, `mark.svg` | The home page's styles; the hero trailer's play control, accessible feature tabs and their animations, AI prompt and install command copy buttons, language picker (`site.js` runs on the manual too) and favicon |
| `site/assets/*.mp4`, `*.jpg`, `panel-*.png`, `wallpaper.jpg` | The 30-second trailer (`promo.mp4`, v3; `--promo-only` re-exports just it and its poster), thirteen feature clips, posters, the three hero fences and the wallpaper, exported by `scripts/make-site-media.py` from the local promo project; the clips of making a fence, tabs, folders and sorting rules and the clips and posters of hiding, search, dialog jump, smart fences, virtual desktops, loose icons, Ctrl+Z and the tools block come from caption-free renders of their manual lessons (`--lessons-only` re-exports just those, `--lessons-only smart tools` only the ones named); `peek.mp4` and `peek.jpg` were recorded with 0.5.7 on a test box, and the script leaves them alone |
| `site/assets/showcase-wallpaper.jpg` | The hero's backdrop: the original wallpaper from the revision-2 Store scene |
| `site/i18n/<language>.json` | Copy for each language; `en.json` is the source and every other file must have the same keys |
| `site/site.json` | Domain, repository URL and the language list |
| `site/compare.html`, `site/compare/<language>.json`, `site/assets/compare.css` | The comparison page at `<language>/compare/`: PecoFence beside Stardock Fences in a table (price, source code, what only PecoFence has, the shared features, Windows versions), what else PecoFence does, and questions with direct answers. A row says Fences lacks something only after a check against Stardock's product page, release notes and changelog. It is built only for the languages that have a JSON file. In those languages the header (wider than 840 px), the footer and a band above the home page's download section link to it. The page names no product other than PecoFence and Stardock Fences, and links only to PecoFence's own pages; when a Fences fact changes, update `checked` and the rows together |
| `site/manual/` | The animated user manual (see [The user manual](#the-user-manual)) |

The build writes `dist/site/`: `index.html` for English, one `<language>/index.html`
per translation, a `404.html` beside each of them, the localized README hero images as Open
Graph and Twitter previews, `CNAME`, `robots.txt`, `sitemap.xml` and the IndexNow key file
(`<indexnow_key>.txt`, key in `site/site.json`). Cloudflare Pages answers a
missing path with status 404 and the nearest `404.html` above it, so `/ja/old-page` gets the
Japanese one; without a top-level `404.html` it would serve the home page instead. The 404
pages can show at any depth, so their links start at the site root. Pages carry `hreflang` alternates, so search engines
send visitors to their language; the header's language picker and the language links
do the same by hand. The picker preserves the current section. The header links to
the manual and GitHub; at 840 px and narrower only the manual link stays (GitHub and
the docs are in the footer), and at 480 px the download button leaves the header to
the hero's buttons.

The page pairs a warm paper-and-lavender hero with a light reading canvas. The
30-second trailer is the hero's visual and the largest element on the page
(`#watch`): on screens at least 861 px tall the headline and primary Store download
link sit in a row above it, and the film's width follows the viewport height so all
of it stays above the fold; on shorter laptop screens it sits beside the copy; on
tablets and phones it comes straight after the headline. It shows its poster
(`promo.jpg`, preloaded) with a large play control and never starts on its own: a
click plays it inline with sound and hands over to the native controls. Without
JavaScript the native controls are shown from the start. The portable download is a
secondary text link.

The hero also links directly to AI configuration through its CLI badge and a secondary action.
The AI + CLI section follows the feature gallery. It presents settings,
organization rules and configuration backup as everyday uses, alongside an illustrative PowerShell
workflow and a localized prompt readers can copy into their coding agent. The CLI guide supplies
the detailed setup instructions. Both copy buttons have independent feedback and select their own
text if clipboard access fails; the prompt and install command remain readable without JavaScript.

The feature gallery shows one feature at a time, with click and Left/Right/Home/End
keyboard navigation. Making a fence comes first, then search and dialog jump; smart fences, a set of fences per
virtual desktop, loose desktop icons and Ctrl+Z close the list. Wider than 840 px the twelve tabs sit
in three rows of four; narrower screens scroll them sideways. Each one plays the manual's animation of it in the page's
language (an iframe of `manual/?only=<lesson>&embed`, `FEATURE_LESSONS` in
`build-site.py`), loaded the first time its tab opens; it plays while in view, has
its own play / pause button and links to the lesson's steps. With JavaScript disabled
all twelve recordings appear with native video controls instead. Four of their covers
come from the revision-2 desktop, tabs, automatic sorting and folder scenes; the Peek cover is
a screenshot of 0.5.7, and the covers of hide/show, search, dialog jump and the four newest
cards are frames of their manual lessons.

Below the gallery, the tools block (`#tools`) shows the manual's tools lesson the way a gallery card
does (`manual/?only=tools&embed`: Settings › Tools with the plugin store, a To-do and a Weather plugin
installed; `assets/tools.jpg`, a frame of that lesson, without JavaScript) and lists three tools
(notes and to-dos, the clock and script fences) side by side. Dialog jump, a switch on
Settings › 速览与搜索, has its own card in the gallery (`feature.dialog.*`).
Its items are drawn like the small details further down, from
`TOOLS` in `build-site.py` and the `tool.*` keys, with the switch names from `locales/`
as titles. Pressing Ctrl twice as Peek's shortcut and the whole-computer search with
Everything are options of Peek (Settings › 速览与搜索); the search card's text
(`feature.search.text`) names only Everything, since pressing Ctrl twice works only after
the user picks it as the shortcut.

Installation requirements expand without JavaScript; the last one names what the
optional extras need (Everything 1.5 for the whole-computer search, Python or Node.js for
those scripts). Clipboard
copying is available on HTTPS and localhost. No external fonts, UI libraries or
additional build dependencies are required.

## Building locally

```powershell
uv run python scripts/build-site.py
```

Open `dist/site/index.html` in a browser. `--base http://localhost:8000` rewrites the
canonical URLs for a local server, and `--strict` fails on any language file whose
keys differ from `en.json` (the deployment workflow uses it).

The build also writes `update.json`, the app's second source for its update check: the app asks
GitHub's API for the latest release and, without an answer within 8 seconds, this file
(`parse_site_update` in `crates/core/src/updates.rs`). It holds the version of the latest
published release, whether that release has a setup, the site's download page, and per language
the first point of the Store notes of that tag (the line of the app's update card): for the
website's languages and for every other language with a file in `docs/store/v2-i18n` (Turkish
is a display language of the program without pages here; `scripts/test-site-update.py`). This is the
one step that needs the network: the release comes from GitHub's API (with `GITHUB_TOKEN` or
`GH_TOKEN` when set, which lifts the limit of 60 requests an hour) and the notes from the tag's
`docs/store/v2-i18n` files. It never takes the version from the checkout, so the file names a
version only once its installers exist. When GitHub cannot be read the build prints a warning and
writes no file; with `--strict` it fails, because a deployment replaces the whole site and would
remove the file. [RELEASING.md](RELEASING.md) says how the file follows a release.

The build also writes `plugins/`, the plugin store at the app's third address (`SITE` and
`file_urls` in `crates/core/src/plugins.rs`), which the app asks when neither GitHub nor jsDelivr
answers. It is the branch `index` of
[DayuanJiang/PecoFence-plugins](https://github.com/DayuanJiang/PecoFence-plugins) as that
repository publishes it, fetched with `git clone`: `index-3.json`, `index.json`, their `.sig`
files and `<commit>/plugins/<id>/<files>`. The clone is made in a temporary folder and checked
out with line-ending conversion and filters switched off, so the copy has the bytes the signatures
and hashes were made for whatever Git settings the build machine has (Git for Windows turns line
ends into CRLF by default), and none of Git's own files enter the site. The build compares every
file `index-3.json` lists with its SHA-256 there before it copies anything, and fails with
`--strict` when the copy is not whole, as for `update.json`. `_headers` makes Cloudflare Pages serve everything under `/plugins/` as
`application/octet-stream` with `no-transform`: the app checks each file's SHA-256, so Cloudflare
must not rewrite a plugin's HTML page, and such a page must not open as a page of this site.
Pages answers `…/index.html` with a redirect to its folder, which the app follows.

## Publishing

The site is served by **Cloudflare Pages** from the project `pecofence`
(`pecofence.pages.dev`), which was created as a direct-upload project: deployments are
pushed to it with wrangler rather than pulled from Git. The custom domain
`pecofence.jiang.jp` is attached to the project; the zone `jiang.jp` lives in the same
Cloudflare account.

### Deploy from this machine

```powershell
uv run python scripts/build-site.py --strict
npx wrangler pages deploy dist/site --project-name pecofence --branch main
```

`npx wrangler login` once beforehand. The `--branch main` deployment becomes production;
any other branch name creates a preview URL.

### Deploy from GitHub

`.github/workflows/website.yml` runs the same two steps on every push to `main` that
touches the site, when the release workflow starts it after publishing a release (so
`update.json` names the new version), and every hour when the plugin store has published a
new plugin list since the site's copy was made (so `plugins/` follows within the hour: the job
`store` compares the signature of `index-3.json` on the store's branch `index` with the site's
copy and the deployment is skipped when they are the same). The plugin repository starts
nothing here, so no token of this repository is kept there.
It needs two repository secrets: `CLOUDFLARE_API_TOKEN`, a token with
**Account → Cloudflare Pages → Edit**, and `CLOUDFLARE_ACCOUNT_ID`. After deploying it runs
`scripts/indexnow.py`, which submits every sitemap URL to IndexNow so Bing and Yandex recrawl
the changed pages; a failure there does not fail the deployment.

### DNS

Pages does not create the record on its own. The zone needs one record, proxied or
DNS-only:

```
CNAME  pecofence  pecofence.pages.dev
```

The domain shows as **Active** in the project's Custom domains tab a few minutes after
the record exists, and Cloudflare issues the certificate itself. The `CNAME` and
`.nojekyll` files in the build output are only meaningful to GitHub Pages and are
harmless here.

### Fallback: GitHub Pages

`.github/workflows/pages.yml` can deploy the same output to GitHub Pages when run
manually from the Actions tab. To use it as the real host instead: in the repository's
**Settings → Pages** set **Source** to **GitHub Actions**, point the DNS record at
`<account>.github.io` (DNS only until the certificate exists), enter
`pecofence.jiang.jp` as the custom domain, and turn on **Enforce HTTPS**.

## Changing copy

Edit `site/i18n/en.json` first, then update every other language file with the same
key. Keep UI terms identical to the language's catalog in `locales/`, and reuse the
wording of the matching README in `docs/readme/`. Strings whose keys are inserted
with `{{raw:...}}` in the template may contain the `<kbd>` and `<code>` markup shown
in `en.json`; everything else is escaped.

## The user manual

`site/manual/` is an interactive manual: 23 lessons whose demos are drawn in HTML and
CSS (a miniature Windows desktop, fences, a scripted pointer with click rings, gesture
captions and keycaps), a step list that highlights in sync, a scrub bar and a half-speed
switch, plus two reference appendices (shortcuts, FAQ). The build writes one copy per
language beside its home page: `/manual/` for English, `/<language>/manual/` for the
others, with the home page's header and footer (`site/partials`, `base.css`) filled into
the page's `<!--manual:header-->` and `<!--manual:footer-->`. Its scripts and stylesheets
get content-hash `?v=` queries at build time, like the site's. The manual is wider than
the home page (a contents column beside each animation), and its header and footer
line up with it.

| Path | Purpose |
|---|---|
| `page.html` | The zh-CN page, the master copy of every lesson's text |
| `manual.js` | Engine and player (`window.PM`). Every demo is a pure function of time, so `?only=<lesson>&bare&seek=<s>` freezes one frame of one lesson; `?only=<lesson>&embed` is the stage alone with a play / pause button, for the home page's gallery |
| `demos/<lesson>.js`, `demos/*.css` | One demo per lesson; `settings-mock.js` draws the settings window for the settings lessons, `smart.css` the smart fence editor (`ui/settings.html` `#seWindow`), `dialogs.css` the pieces of Windows itself (a message box, a notification, the name of a virtual desktop) |
| `assets/` | Icons, the wallpaper and the logo used inside the demos |
| `i18n/<language>.json` | Translations: `page` maps each text block of `page.html` (inner HTML) and `stage` maps each Chinese string literal of the demos (plain text) to the language |

Edit lessons in `page.html` and the demo scripts, then refresh the translation files:

```powershell
uv run python scripts/manual_i18n.py --prefill en zh-TW ja ko de fr es pt-BR ru it   # add new keys
uv run python scripts/manual_i18n.py --check                                     # coverage per language
uv run python scripts/manual_i18n.py --build ja                                  # preview into .cache/manual-build/ja (no site header)
```

`--prefill` fills demo strings that are the app's own UI text from `locales/<language>.json`,
so the demos show the words the app really uses; translate the remaining keys by hand.
Text in the page that names app UI must use the same catalog wording. `build-site.py
--strict` fails while any manual string of any language is untranslated. Demo texts are
replaced as whole literals at build time, so lookups such as a menu row found by its
label keep working in every language; menus grow to fit longer translations and long
fence titles ellipsize like the app. A few demo texts follow the page language in code: the
search lesson types `hyjl` (the pinyin initials of 会议记录) on the Chinese pages and the
start of the translated 会议记录 elsewhere, so that word must appear unchanged inside the
translated file names that contain it; the clocks and script fence footers of the tools
lessons show `10:24 AM` in English. The fence of an example script is titled as its menu
line reads (`天气`, `GitHub 仓库动态`, `电脑状态`: the app's catalog text, like the row titles of
the 小工具 page), and its footer names the script file (`天气.ps1`, `GitHub 动态.ps1`,
`电脑状态.ps1`, translated as the app translates them). What the example scripts print is not translated like other demo
text: the app writes the Chinese examples for both Chinese languages and the English ones
for every other language (`crates/app/src/scripts.rs`, `example`), so the weather lines,
「刷新」 and the rows of 电脑状态 stay Simplified Chinese on the zh-TW page
and English on the other pages, and the page text quotes them the same way. The settings
window demos follow `ui/settings.html` card by card in the stretch they show (a new card,
button or menu item in the app belongs in the demo too). The lessons describe the real
app: check behaviour and UI strings against the code (`crates/app/src/app/menus.rs`,
`ui/settings.html`) when changing them.

## Refreshing media

`uv run --with pillow python scripts/make-site-media.py` regenerates the trailer, panels and
wallpaper from `extras/pecofence-promo/`, and the feature clips and most of their posters from the
lesson renders under `.cache/store-trailers/out/en/`; both are local, ignored directories. A file whose
source is not on the computer stays as it is, and the script prints a line that names both.
Revision-2 scene captures and original wallpaper under `.cache/store-v2/` supply the
current hero backdrop and feature covers. Add `--stills-only` to update only these images
without re-encoding the unchanged videos.
The exported files in `site/assets/` are checked in so the site builds anywhere.

`uv run --with pillow python scripts/make-readme-media.py --stills-only` regenerates
the eleven README/share images from that same desktop and the shared copy under
`docs/store/v2-i18n/`. The generated share URLs contain each image's content hash,
and Open Graph/Twitter metadata declares the corresponding localized image.

## Analytics

The template loads the Cloudflare Web Analytics beacon (site `pecofence.jiang.jp` in the
Cloudflare account, token in `site/template.html`). It counts page views and Core Web
Vitals without cookies or fingerprinting; the dashboard is under **Analytics & Logs →
Web Analytics** in Cloudflare.
