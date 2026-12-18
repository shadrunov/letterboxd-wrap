# Letterboxd Wrap

[shadrunov](https://shadrunov.github.io/letterboxd-wrap/shadrunov/) · [cokewithglitter](https://shadrunov.github.io/letterboxd-wrap/cokewithglitter/)

Rust generates static all-time and calendar-year reports, with a matching JSON file for every page. The browser only switches tabs, shows tooltips and shares links.

## Build and update

- Run `cargo test --locked` and `cargo run --locked -- build` for an offline build from the saved data. Serve `_site` with any static HTTP server. Posters load from Letterboxd. Run `cargo run --locked -- bundle` to cache TMDB thumbnails locally and rebuild, as Pages does.
- For a live refresh put [curl-impersonate v2.4.2](https://github.com/lexiforest/curl-impersonate/releases/tag/v2.4.2) on PATH or set CURL_IMPERSONATE to its curl_chrome154 wrapper. Run `cargo run --locked -- sync`. No cookies, API keys or login required.
- Add a public username with a film library and diary to accounts.txt, run sync and commit the data. The repository and reports are public. Avoid adding private exports or credentials.
- GitHub Actions rebuilds on pushes to main. Daily at 05:17 UTC and on manual dispatch it also refreshes both libraries, diaries and featured lists, fills missing film and portrait data, saves snapshots and deploys to Pages. If a full import fails, the workflow looks for new diary entries in public RSS and requires overlap with the latest saved viewing. It keeps existing lists and credits during this fallback. Edits, deletions, backdated viewings and watched films without diary entries need a full import. If neither source can be reconciled, deployment stops. Failed individual list reads keep the previous list. A newly added account needs a sync before an offline build.
- The HTML parser depends on Letterboxd markup and availability. Cached metadata, including community averages, is a snapshot from first import. Remove a film's catalogue entry before syncing to refresh that film.

## Counting rules

All-time film counts use distinct public watched films. Hours count each film at least once plus additional diary viewings. Year reports use only that year's diary and its latest entry per film for ratings. Unknown runtimes are omitted. Streaks count consecutive Monday–Sunday weeks with a viewing. The diary chart uses months on year pages. Ratings exclude unrated films.

The three highest-rated decades require ten rated films each (three on year pages). Genre, production country and primary language rankings require four ratings, other group averages three. Cast and crew are grouped by display name. Public themes and mini-themes are available in place of proprietary Nanogenres. Collection progress uses the union of public related film links for groups of at least three, so large or unreleased collections can differ. The map uses present-day borders and matching country names. Historic film countries still count in totals. These are independent calculations and can differ from Letterboxd.

## Sources

Public Letterboxd pages supply film data, artwork links, featured lists, header graphics and selected CSS rules from member-statistics-GplNE2Aj.css. Adapted from [theo’s stats](https://letterboxd.com/whentheometfilm/stats/) and [Scott’s stats](https://letterboxd.com/scottinterrante/stats/). Typography uses locally served Graphik Web and Tiempos Text Web from the Letterboxd stylesheet. Portraits use TMDB images. Map geometry is derived from [Natural Earth](https://www.naturalearthdata.com/). This project is independent of Letterboxd and TMDB.
