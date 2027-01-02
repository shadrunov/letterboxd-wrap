# Letterboxd Wrap

static page with detailed Letterboxd stats.

* live: [shadrunov](https://shadrunov.github.io/letterboxd-wrap/shadrunov/)
* to include a top-of-the-year list to year's wrap, add a tag, e. g. `top2026`

<details>
  <summary>for agents</summary>

  ## Build and update

- Run `cargo test --locked` and `cargo run --locked -- build` for an offline build from the saved data. Serve `_site` with any static HTTP server. Posters load from Letterboxd. Run `cargo run --locked -- bundle` to cache TMDB thumbnails locally and rebuild, as Pages does.
- For a live refresh put [curl-impersonate v2.4.2](https://github.com/lexiforest/curl-impersonate/releases/tag/v2.4.2) on PATH or set CURL_IMPERSONATE to its curl_chrome154 wrapper. Run `cargo run --locked -- sync`. No cookies, API keys or login required.
- Add a public username with a film library and diary to `accounts.txt` and push to main. The workflow imports the account and adds it to the menu automatically. If the first import is blocked, the workflow fails before deploying. The account can be retried on the next run. The repository and reports are public. Avoid adding private exports or credentials.
- GitHub Actions runs on pushes to main and Sundays at midnight UTC. Each run refreshes the configured libraries, diaries and featured lists, fills missing film and portrait data, saves snapshots and deploys to Pages. The importer retries a paginated request once when Cloudflare returns a challenge. If a full import fails for an account with a saved snapshot, the workflow tries public RSS with diary overlap, then the public diary with coverage back to the oldest saved viewing. Edits, deletions, backdated viewings and watched films without diary entries can require a full import. If the account cannot be refreshed, the workflow fails and the previous deployment stays live. Failed individual list reads keep the previous list. Offline builds omit pending accounts.
- The HTML parser depends on Letterboxd markup and availability. Cached metadata, including community averages, is a snapshot from first import. Remove a film's catalogue entry before syncing to refresh that film.

## Watchlist archive

Each workflow run executes `cargo run --locked -- archive` for the accounts in `accounts.txt`. The latest complete public watchlist replaces `data/watchlists/YYYY/username.json` for the current UTC year. A failed or incomplete fetch preserves the previous file. Git history retains older revisions. The site does not publish an archive view.

Each snapshot records the capture time and maps Letterboxd IDs to film slugs. The last successful push of the year supplies the baseline for matching next year's diary. Films added later are outside that baseline. A removal alone does not establish a watch.

## Counting rules

All-time film counts use distinct public watched films. Hours count each film at least once plus additional diary viewings. Year reports use only that year's diary and its latest entry per film for ratings. Unknown runtimes are omitted. Streaks count consecutive Monday–Sunday weeks with a viewing. Annual hours, weekly activity and ratings spread include repeat viewings. Ratings exclude unrated films.

### Rankings

Wrap computes the tables from the public library and diary. The reference stats page states the four-rating minimum for genres, countries and languages and the three-rating minimum for themes and Nanogenres. The other cutoffs and tie rules below are local choices.

| Section | How Wrap orders the results |
| --- | --- |
| Most watched films | Number of diary entries for each film, starting at two. Show up to 36. |
| Cast, directors and crew | Most Watched counts distinct films per display name. Cast excludes documentaries. Highest Rated averages the member’s ratings across at least three distinct rated films. People with the same name can be combined. |
| Genres, countries and languages | Count every genre and country but only the first language. Highest Rated needs four distinct rated films. |
| Themes and Nanogenres | Combine broad and detailed themes in the Themes column. Count each Nanogenre listed on the film’s [Nanogenres page](https://letterboxd.com/film/parasite-2019/nanogenres/) once per film. Highest Rated needs three distinct rated films. |
| Decades | Average at least ten rated films for all-time reports. Show the top three decades with up to 20 top-rated posters each. |
| Rated higher or lower | Subtract the cached community average from the member’s rating. Show up to 12 of the largest differences in each direction. |
| Collections | Use the union of public related-film links. Include groups of at least three titles with at most one unwatched. Sort by watched count. Large or unreleased collections can differ from Letterboxd. |

For grouped results, equal averages favor more watched titles, then names in ascending order. Rewatches do not add extra weight to group averages. The map uses present-day borders. The full country list also includes historical countries.

### Source coverage

Run `cargo run --locked -- nano` to fill missing Nanogenres in the catalogue. A confirmed empty page contributes no labels. Failed pages are retried on the next sync. Run `cargo run --locked -- portraits` after building to look up people listed in both ranking tabs across all years. A missing photo falls back to the person's initial. Both lookups run during sync.

## Sources

Public Letterboxd pages supply film data, artwork links, featured lists, header graphics and selected CSS rules from member-statistics-GplNE2Aj.css. Adapted from [theo’s stats](https://letterboxd.com/whentheometfilm/stats/) and [Scott’s stats](https://letterboxd.com/scottinterrante/stats/). Typography uses locally served Graphik Web and Tiempos Text Web from the Letterboxd stylesheet. Portraits use TMDB images. Map geometry is derived from [Natural Earth](https://www.naturalearthdata.com/). This project is independent of Letterboxd and TMDB.

## Annual reports

Compared with [Scott’s 2024](https://letterboxd.com/scottinterrante/year/2024/), [2025](https://letterboxd.com/scottinterrante/year/2025/), [Theo’s 2021](https://letterboxd.com/whentheometfilm/year/2021/) and [2026](https://letterboxd.com/whentheometfilm/year/2026/).

| Report element | Source and differences |
| --- | --- |
| Diary Entries, Reviews, Lists, Likes | The first two links retain the year. Lists and Likes open the full profile sections. Reviews count public diary review links. Lists use the publication dates of lists still public. |
| Longest streak | Links to the month of the first viewing in the longest run. Equal runs use the earliest one. |
| By week, milestones, breakdown | Average per month and week use elapsed calendar periods. Weeks stop at year boundaries. Premieres use the film year. The watched grid uses distinct titles in reverse diary order. |
| Likes and watchlist | Public recent activity ends after a short window. These partial counts accumulate across imports, using UTC dates and the highest observed daily counts to avoid counting the same page twice. These partial counts remain in the JSON only. Annual pages omit both because the feed cannot establish full-year totals. Watched counts distinct films whose first diary entry on or after a recorded addition falls in the report year, including additions from earlier years. Manual removals are unavailable. |
| Most liked and highs and lows | Review and list links use public like counts at import. Popularity uses rating count. Release dates use the earliest listed date. |
| Unseen films | Wrap takes the public release-year ranking and excludes each account’s entire watched library. The separate friends ranking averages public ratings by release year among followed accounts. At least 10% must have rated each film. Wrap stores only the aggregate top twelve and refreshes the current and previous years on full sync. Letterboxd’s weighting may differ. |

Top Films uses public lists tagged topYYYY, for example [Scott’s Top 2025](https://letterboxd.com/scottinterrante/list/top-2025/). Without a matching tag the year opens directly with By Week. The four latest qualifying years appear on the all-time page. The featured review includes up to 280 characters of public text.

The full sync runs the public list, review and recent activity import (`extras`) and refreshes the unseen film pool (`recommendations`). When full import fails, the workflow still polls public lists and keeps the previous list snapshot if that request fails. Use `details` to backfill missing credit and filter links.

</details>
