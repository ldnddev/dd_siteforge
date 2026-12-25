# Architecture

Terminal-UI CMS for authoring framework-native static pages. Built in Rust on `ratatui` (rendering), `crossterm` (terminal events), `serde`/`serde_json` (state persistence), and `handlebars` (HTML export). Single-binary, no server, no database.

Living product spec: `docs/SPEC.md`. Visual contract: `LDNDDEV_TUI_VISUAL_STANDARD.md`.

## Crate Layout

```
src/                         TUI binary (dd_siteforge). Depends on dd_siteforge_core.
  main.rs                    CLI entry: init-site / init-templates / init-scaffold / show-site / validate-site / export-html / tui
  tui/mod.rs                 App shell (struct, run loop, save/autosave)
  tui/draw.rs                header / sidebar / details / footer frame
  tui/events.rs              keyboard, mouse, Pages-panel dispatch
  tui/modals/                Modal enum + paint / prompts / pickers / form_edit / events / export / toasts
  tui/tree/                  layout tree (build, nav, expand, open, edit, items, columns)
  tui/details/               Details panel (ascii maps, click-to-select). Labels come from core.
  tui/theme.rs               TUI theme load
  tui/help.rs                F1/F2 modal text
  tui/form_textarea.rs       FormEdit textarea layout
  tui/util.rs                small TUI helpers
crates/dd_siteforge_core/    UI-free library. site.json, forms, export, init, preview server.
  model.rs                   Site → Page → PageNode → SectionComponent typed tree (serde)
  storage.rs                 JSON load/save
  validate.rs                validate_site() + validate_site_with_root() (missing-image)
  health.rs                  page health lines
  renderer.rs                typed-model → HTML via handlebars templates
  markdown.rs                copy fields → HTML / plain text
  search_index.rs            flattened search-index.json for client-side search
  og_image.rs                share-image dimensions
  export.rs                  HTML, sitemap, robots, 404, asset copy
  templates.rs               bundled + live templates/; seed into source/templates
  scaffold.rs                embed Grunt/source/Lando/DDEV; seed on init; optional ~/.config overlay
  serve.rs                   local preview server
  session.rs                 recents and last selection (session.json)
  asset_build.rs             lando/npx grunt build command
  editform/                  EditForm field contracts
  cursor.rs                  model ⇄ form state, including the #RRGGBB rule
  component_kind.rs          insert-picker kinds and which region accepts each
  labels.rs                  enum cycle helpers and component labels
crates/ldnddev_theme/        Omarchy theme load/save (unchanged)
source/                      framework source (js, scss, fonts, favicon; images are local)
Gruntfile.js                 builds source/{js,scss} → web/assets
package.json                 npm run build / dev
.lando.yml                   optional Lando (host npm is the contract)
.ddev/                       optional DDEV
```


## Content Hierarchy

```
Site
├── header (DdHeader)         always present
├── footer (DdFooter)         always present
├── pages: Vec<Page>
│   ├── head (DdHead)         page label, slug, meta title/description, SEO
│   └── nodes: Vec<PageNode>  ordered top-level blocks
│       ├── Hero(DdHero)      standalone, no wrapper
│       └── Section(DdSection)
│           └── columns → components
├── export_dir: Option<String>
├── base_url: Option<String>  origin for canonical / OG / sitemap
└── lang: String              <html lang>, default "en"
```

## Components

**Top-level (Page node):** `dd-hero`, `dd-section`.

**Section components:** `dd-alert`, `dd-banner`, `dd-blockquote`, `dd-card`, `dd-cta`, `dd-filmstrip`, `dd-image`, `dd-milestones`, `dd-modal`, `dd-rich_text`, `dd-slider`, `dd-alternating`, `dd-accordion`, `dd-navigation`, `dd-spacer`, `dd-tabs`, `dd-timeline`, `dd-search-results`, `dd-headline`, `dd-oembed`.

**Header / Footer slots:** every section component, including `dd-header-search` and `dd-header-menu`. Those two stay off page sections. `dd-hero` stays a page node.

Fields live in `crates/dd_siteforge_core/src/model.rs`, edit forms in `crates/dd_siteforge_core/src/editform/`, HTML in `templates/dd-*.hbs`, and checks in `crates/dd_siteforge_core/src/validate.rs`.

## Renderer

- Iterates `site.pages` in order. Home (`index`) is always `index.html`. Nested slugs (`blog/entry`) create folders. With site `pretty_urls`, non-home pages write `{slug}/index.html` (so `blog` → `blog/index.html`, `blog/entry` → `blog/entry/index.html`); otherwise `{slug}.html`. Nested pages prefix `href`/`src`/`poster`/`srcset`/`data-search-index` with `../` so `assets/`, page links, and `search-index.json` still resolve. Meta `content` (viewport, robots, description, OG titles) is not prefixed. Canonical, `og:url`, schema `url`, and sitemap `<loc>` use `base_url` plus the public path (`/` home, `/{slug}/` pretty, `/{slug}.html` otherwise). A stored canonical path such as `/page/` is joined with `base_url`. Auto 404 writes root `404.html` with an `<h1>`, no self-canonical, and origin- or `/`-prefixed assets so CSS still loads at deep missing URLs. Sitemap `<lastmod>` is the page Updated date, otherwise the Publish date, otherwise the UTC export date (`YYYY-MM-DD`). Noindex pages are omitted.
- Share image tags are the same on every page: `og:image`, `og:image:secure_url`, `og:image:alt`, `og:image:width`, `og:image:height`, `og:image:type`, `twitter:card`, `twitter:image`, `twitter:image:alt`. The URL is page `og_image`, else the first hero image, else site `default_og_image` (`/assets/images/og-default.png`). Alt follows page `og_image_alt`, else the hero alt, else `default_og_image_alt`. Width and height are read from `source/images/` when the URL is `assets/images/…`; otherwise page `og_image_width` / `og_image_height`, else the site defaults (1200×630). Type comes from the file format, else the extension (`image/png`, `image/jpeg`, `image/webp`). `twitter:card` is site `default_twitter_card` (`summary_large_image`) unless the page sets `summary`. `og:type` stays `website`. JSON-LD `image` uses the same absolute URL. Home and the generated 404 emit one page object. Every other page emits an `@graph` of that page node plus a `BreadcrumbList` (Home, then each existing ancestor slug, then the current page). Article and BlogPosting use `headline`, `datePublished`, `dateModified` (Updated date, or Publish date when Updated is empty), the site Person author, and a publisher that is the site Publisher `@id` or an Organization named for the site. A WebPage does not emit those dates. The new-page picker row Blog post seeds a hero and section, Schema Type `BlogPosting`, and today's Publish date. Schema Type remains the content type.
- `dd-hero` / `dd-section` / each section component has a dedicated `render_*` fn in `crates/dd_siteforge_core/src/renderer.rs`.
- Special cases:
  - `dd-accordion` emits FAQ JSON-LD only when `parent_type == -faq`.
  - `dd-blockquote` emits Quotation JSON-LD.
  - `dd-modal` derives `parent_modal_id` from `parent_title` (HTML-id-safe).
  - `dd-slider` derives `parent_uid` from `parent_title`; `uid-<random6>` fallback.
  - Copy textareas with the Expand control (`dd-hero.copy`, `dd-rich_text.parent_copy`, `dd-cta.parent_copy`, `dd-alert.parent_copy`, `dd-modal.parent_copy`, `dd-blockquote.parent_copy`, and `child_copy` on card / accordion / alternating / milestones / slider / tabs / timeline items) accept CommonMark (headings, lists, thematic breaks, code, tables, strikethrough) or raw HTML, converted at export. JSON-LD `text` fields keep the authored source.
- SAL: `sal` style (`no-animation` omits attributes), optional `sal_duration` / `sal_delay`. Collection stagger is author delay + `100 × index`, cap 1000.
- Links: `DdLink` (`url`, `label`, `target`, `style` `-primary`/`-secondary`/`-tertiary`/`-ghost`). Hero max 2; CTA / alternating items / slider items max 4. Card and milestones keep one optional link plus style.
- Media: `Media` enum on hero, banner, alternating items, slider items (`none` / `image` / `oembed` / `local-video`). Shared `_media.hbs` partial. CTA/card/filmstrip/blockquote/`dd-image` stay image-only.
- Section visual options: width (`section_class`), optional `-bg-muted` / `-no-padding` / extra CSS / ARIA label / SAL. HTML `id` on `<section>`.
- Hero overlay / copy position: optional `-overlay-light` / `-overlay-dark` and `-left` / `-center` / `-right` on `.dd-hero` next to width. Optional HTML `id` (emitted when set). ARIA label defaults to `"Introduction"`.
- Spacer: size tokens `-sm`…`-xxxl`, optional `-divider`, `aria-hidden="true"`. No SAL.
- Tabs: `parent_id`, orientation `-horizontal`/`-vertical`, ARIA label default `"Content tabs"`, SAL on the root, items of label + markdown panel. Buttons with APG tablist roles; first tab active.
- Timeline: optional ARIA label default `"Timeline"`, SAL stagger on items, events with year, optional datetime, title, heading 2–6 (default 3), markdown copy, optional image. `<ol>` of events. Datetime required when year is not YYYY / YYYY-MM / YYYY-MM-DD.
- Data table: required caption, optional `-dense`, optional scroll label (default `"{caption}, scrollable"`), optional empty message, 1–5 columns (label / align / sortable), rows of text or `dd-badge` cells. First cell is `<th scope="row">`. No SAL. `sort_key` is derived from the column label slug. JS owns overflow `tabindex`/`role`/`aria-label`.
- Search results: SAL component (`dd-search-results`) that renders the `.dd-search-page` form, status, and results list. Title, placeholder, and form action stay in the template. Kit JS fills results from `search-index.json`. Valid in page, header, and footer sections. Search-index export skips its copy; the page still indexes from `head.title`.
- Headline: plain-text heading (`dd-headline`). The heading element is the root (`h2`–`h6`, default `h2`); there is no wrapper and no `h1`. Optional custom class and SAL sit on that element. The `id` is the kebab-case text (`Five Seconds` → `five-seconds`) so a table of contents can target it; duplicates and ids already used on the page get `-2`, `-3`, …. Kit `h2`–`h6` styles apply; no new stylesheet. Valid in page, header, and footer sections. Page health and the search index record the text as a heading.
- oEmbed: YouTube or Vimeo URL (`dd-oembed`). Export wraps the player iframe in `<div class="dd-oembed">`. Insert lands only in a section column (page, header, or footer). A hero row rejects it. No SAL. The iframe title is "YouTube video" or "Vimeo video". Search index skips the URL.
- Site options: header CTA + banner on `DdHeader`; footer blurb / copyright on `DdFooter`; optional GA4 measurement id (`G-` plus letters and digits) on `Site`. Export prints that id inside the Consent Mode block in `_head.hbs` and omits the block when the id is empty or invalid.
- Static export: `crate::export::export_site(&site, &out, site_root)`. Writes page HTML (see slug rules above), copies Grunt `web/assets/{css,js,fonts,favicon,vendors}` when the dest is not already `web/` (does not clobber a local `grunt build`), fills missing fonts from `source/fonts` and favicon from `source/favicon`, copies `<site_dir>/source/images/` → `<out>/assets/images/`, plus `sitemap.xml`, `search-index.json`, `robots.txt`, and `404.html` when no author 404 page exists. `grunt build` copies the font files; `grunt favicon` rebuilds `web/assets/favicon/` from `source/favicon/favicon.png`.
- `search-index.json` is a flattened per-page index for client-side JS search (`v`, `pages[]` with `url`, `path`, `title`, `description`, `body`, `headings`, optional `image`, the share image path). Same noindex skip as sitemap. Header/footer copy is omitted. `url` is `page_href`; `path` is the display path (`/` for home, `/{slug}/` pretty, `/{slug}.html` otherwise). Description is meta, then og, then a ~160-character body excerpt. Body is identifying copy with markdown stripped, whitespace collapsed, capped at 12k characters. Pages stamp `data-search-index="search-index.json"` on `<html>`; nested pages prefix that attribute with `../`.
- Asset and page hrefs are relative to the export root (`assets/css/style.min.css`, `contact.html` or `contact/index.html`). Nested pages prepend `../`. `Ctrl+P` / `serve` start a local HTTP server so those paths resolve; a directory URL serves `index.html`.

## Validation

`validate_site(&Site) → Vec<String>`: structural checks (unique slugs and output paths, nested slug segments, paired link fields, required fields per component, etc.).

`validate_site_with_root(&Site, Option<&Path>)`: superset that also resolves every `assets/images/*` URL against `<root>/source/images/` (pages, header, footer, `og_image`, and the site `default_og_image`) and reports missing files as `Missing local image: …`. CLI `validate-site` / `export-html` / `serve` and the TUI F3/export/preview gates all use this when a site path is known.

## TUI Loop

`fn run<B: Backend>(&mut self, terminal: &mut Terminal<B>)`:

```
draw once
loop:
  poll a running Lando/npx grunt build (toast when it finishes)
  wait until an event, autosave due, toast expiry, or ~200ms while a build is running
  drain every pending event, then mark_dirty_if_changed only if a handler mutated the site
  prune expired toasts
  tick_autosave(now)
  draw only if the UI changed
```

Key release, mouse move/up, and focus events skip the following frame. The 200ms build poll does not paint unless a message arrived. Toast expiry and a successful autosave (header `*`) still force a redraw. `Event::Resize` always redraws so mouse hit-tests stay current.

Bracketed paste is enabled for the session. `Event::Paste` inserts the clipboard as one string in forms and prompts. Navigation keys skip the JSON dirty snapshot.

### Key bindings (global)

| Key | Action |
|---|---|
| `F1` | Help (scrollable) |
| `F2` | Theme info modal (source + status + color details; same layout as F1) |
| `F3` | Validate site → modal on errors, success toast otherwise |
| `F4` | Page health for the current page (SEO, alt text, headings, internal links) |
| `Ctrl+E` | Export site (validate gate → render → copy source/images/) |
| `Ctrl+P` | Preview current page (validate → export → local HTTP server → browser). A second press re-exports and reuses the tab. Local HTML includes a live-reload snippet |
| `Ctrl+B` | Build CSS/JS: `lando grunt build` when `.lando.yml` exists, else `npx grunt build`. Inside tmux this chord does not arrive; build from the command palette |
| `?` / `Ctrl+F` | Find in the site (page titles, copy, field values) and jump the tree |
| `:` / `Ctrl+K` | Command palette |
| `s` | Save (writes `<path>` + `<path>.backup`) |
| `/` | Insert component fuzzy picker |
| `.` | Repeat last insert |
| `Tab` / `Shift+Tab` | Next/prev page |
| `1` / `2` / `3` | Sidebar focus: Regions / Pages / Layout |
| `Ctrl+R` | Redo last tree edit |
| `Ctrl+Q` | Quit (confirms if unsaved) |

### Pages panel (`[2] Pages`)

`Ctrl+N` add (template picker, then page HEAD form) · `u` undo delete · `Space`/`h`/`l` expand/collapse nested slug children (`blog/entry` under `blog`) · `r` rename. The list is a tree by slug path; missing intermediate pages nest under the longest existing parent.

### Layout panel (`[3]`)

`Up/Down` or `j/k` move row · `g` first · `h`/`l` collapse/expand · `Space` toggle expand · `Enter` edit row · `d` delete selected grain · `y` copy · `p` paste after · `u` undo · `Ctrl+R` redo · `.` repeat last insert · `c/v` prev/next column · `r/f` edit column id/width-class (ids are `{section-id}-…`). Selecting `[HEAD]` prepends a page-health checklist in Details.

### Edit modal

`Tab` / `Up/Down` navigate fields · `Left/Right` cycle enum values · `Ctrl+←` / `Ctrl+→` word jump · `Ctrl+Backspace` delete word · `Delete` forward-delete · `Shift+←/→/↑/↓` (and Shift+Home/End/Ctrl+arrows) select a range · `Ctrl+A` select all · unshifted `Left`/`Right` jump to the start/end of a range · typing, paste, Backspace, and Delete replace the range · `Ctrl+Z` undo last text edit · terminal paste inserts in one shot · `Ctrl+S` save (refreshes a running preview) · `Esc` cancel · `Ctrl+P` (in URL field) opens image picker (image fields) or page picker (link fields). Click any input box to focus it; drag or Shift+click selects; double-click selects a word. Mouse wheel scrolls the field list. Textareas wrap on word boundaries.

### Image / Page pickers

`↑/↓` move · `←` parent dir (image only) · `→`/`Enter` descend or pick · type to filter · `Esc` cancel.

## Theme + Visual Shell

Theme load is strict (`dd-tui-template-master.md`, with dd_vault as the tie-break):
1. `./dd_siteforge_theme.yml` (local)
2. `$XDG_CONFIG_HOME/ldnddev/dd_siteforge_theme.yml` when that variable is set, else `~/.config/ldnddev/dd_siteforge_theme.yml`
3. Built-in defaults

Every theme file must contain `version: 1` at the top level (validated on load; bad/missing version falls back with a Warning toast).

`header_quotes` (optional top-level list) overrides the 5 built-in rotating header taglines (chosen once at App::new using time ^ pid).

The TUI now exposes `theme.app_shell` and `theme.active_border` (Style) for the standard header/footer.
`theme.modal_header` colors inner section headers on the Settings sheet.
F1, F2, Ctrl+/, and Ctrl+, toggle one Settings sheet. Themes is first, Help is last. The sheet is the right half of the body.
Header title is `dd_siteforge` (product name only). Footer starts with `F1: Settings` at 80 columns and wider, and `F1:Settings` below that. Quit is `Ctrl+Q: Quit` or `^Q:Quit`.

See `src/tui/draw.rs` and `src/tui/theme.rs` (AppTheme::load, choose_header_copy) for the concrete implementation.
The Details panel title now includes current page context ("Details — 03: Home").
Former persistent status messages are delivered as toasts.

## Storage + Autosave

- JSON via serde, pretty-printed.
- Dirty-detection compares a serialized snapshot of the site against `last_saved_json` after each event.
- Autosave: 2s debounce → write to current path. Skipped when no path is set.
- Manual `s`: writes `<path>` AND a byte-identical `<path>.backup` (last-known-good checkpoint).
- On load: if `<path>.backup` exists and differs from `<path>`, surface an Info toast.

## Testing

`cargo test -q` — 102 TUI tests; 152 crate-wide across model, storage, validate, and TUI integration paths. Integration tests drive the App via synthesized key events using the in-tree `send_key` helper.
