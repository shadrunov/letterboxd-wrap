pub mod features;
pub mod tags;
pub mod watchlist;
use super::*;
use scraper::{ElementRef, Html, Selector};
use std::{process::Command, thread::sleep, time::Duration};
fn sel(s: &str) -> Selector {
    Selector::parse(s).unwrap()
}
fn attr<'a>(row: ElementRef<'a>, q: &str, key: &str) -> Result<&'a str> {
    row.select(&sel(q))
        .next()
        .and_then(|e| e.attr(key))
        .with_context(|| format!("missing {q} {key}"))
}
#[derive(Debug)]
struct CloudflareChallenge(String, String);

impl std::fmt::Display for CloudflareChallenge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: Cloudflare challenge (HTTP {})", self.0, self.1)
    }
}

impl std::error::Error for CloudflareChallenge {}

pub fn get(path: &str) -> Result<Html> {
    ensure!(path.starts_with('/'));
    sleep(Duration::from_millis(800));
    let out = Command::new(std::env::var("CURL_IMPERSONATE").unwrap_or("curl_chrome154".into()))
        .env_remove("CURL_IMPERSONATE")
        .args([
            "-fsSL",
            "--max-time",
            "40",
            "--retry",
            "2",
            "--write-out",
            "%{stderr}\ncloudflare: %header{cf-mitigated} %{http_code}\n",
            &format!("https://letterboxd.com{path}"),
        ])
        .output()?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    let (diagnostic, response) = stderr
        .rsplit_once("\ncloudflare: ")
        .unwrap_or((&stderr, ""));
    if let Some(status) = response.trim_end().strip_prefix("challenge ") {
        return Err(CloudflareChallenge(path.to_owned(), status.to_owned()).into());
    }
    ensure!(
        out.status.success(),
        "{path}: {} {} bytes {}",
        out.status,
        out.stdout.len(),
        diagnostic.trim_end()
    );
    Ok(Html::parse_document(&String::from_utf8(out.stdout)?))
}
fn pages(
    base: &str,
    query: &str,
    mut visit: impl FnMut(ElementRef, ElementRef) -> Result<()>,
) -> Result<()> {
    let mut url = base.to_string();
    for n in 2.. {
        let doc = match get(&url) {
            Err(error) if error.is::<CloudflareChallenge>() => {
                eprintln!("{error}. Retrying once after a pause.");
                sleep(Duration::from_secs(3));
                get(&url)?
            }
            result => result?,
        };
        let selector = sel(query);
        let mut rows = doc.select(&selector).peekable();
        ensure!(rows.peek().is_some(), "no rows on {url}");
        for row in rows {
            visit(doc.root_element(), row)?;
        }
        let Some(next) = doc.select(&sel("a.next")).next() else {
            break;
        };
        url = format!("{base}page/{n}/");
        ensure!(
            next.attr("href") == Some(&url),
            "unexpected next page at {base}"
        );
    }
    Ok(())
}
fn rating(row: ElementRef) -> Option<f64> {
    row.select(&sel(".rating"))
        .next()?
        .value()
        .classes()
        .find_map(|s| Some(s.strip_prefix("rated-")?.parse::<f64>().ok()? / 2.))
}
fn diary_date(row: ElementRef) -> Result<String> {
    let date = attr(row, ".daydate", "href")?
        .split("/for/")
        .nth(1)
        .context("date")?
        .trim_end_matches('/')
        .replace('/', "-");
    date.parse::<chrono::NaiveDate>()?;
    Ok(date)
}
fn library(path: &str) -> Result<V> {
    let mut data = json!({"films":{},"diary":[]});
    pages(path, "li.griditem", |root, row| {
        if data["name"].is_null() {
            data["name"] = json!(attr(root, ".avatar img", "alt")?);
            data["avatar"] = json!(attr(root, ".avatar img", "src")?);
        }
        let slug = attr(row, "[data-item-slug]", "data-item-slug")?;
        let name = attr(row, "[data-item-name]", "data-item-name")?;
        let year = name
            .strip_suffix(')')
            .and_then(|s| s.rsplit_once('('))
            .and_then(|(_, y)| y.parse::<u32>().ok());
        ensure!(data["films"][slug].is_null(), "repeated {slug}");
        data["films"][slug] = json!({"title":attr(row,"img","alt")?,"year":year,"rating":rating(row),"liked":row.select(&sel(".icon-liked")).next().is_some()});
        Ok(())
    })?;
    Ok(data)
}

fn refresh_diary(user: &str, data: &mut V, require_library_match: bool) -> Result<()> {
    let mut diary = Vec::new();
    let mut ids = BTreeSet::new();
    pages(
        &format!("/{user}/diary/films/"),
        "tr.diary-entry-row",
        |_, row| {
            let slug = attr(row, "[data-item-slug]", "data-item-slug")?;
            let day = diary_date(row)?;
            ensure!(
                ids.insert(row.attr("data-viewing-id").context("id")?.to_owned()),
                "duplicate viewing"
            );
            let rating = rating(row);
            if data["films"][slug].is_null() {
                ensure!(!require_library_match, "missing film: {slug}");
                let title = row
                    .select(&sel(".col-production h2"))
                    .next()
                    .context("missing diary film title")?
                    .text()
                    .collect::<String>();
                let year = row
                    .select(&sel(".col-releaseyear"))
                    .next()
                    .and_then(|cell| cell.text().collect::<String>().trim().parse::<i64>().ok());
                ensure!(!title.trim().is_empty(), "empty diary film title: {slug}");
                data["films"][slug] = json!({"title":title.trim(),"year":year,"rating":rating,"liked":row.select(&sel(".col-like .icon-liked")).next().is_some()});
            }
            let rewatch = !attr(row, "td.col-rewatch", "class")?.contains("icon-status-off");
            diary.push(json!({"slug":slug,"date":day,"rating":rating,"rewatch":rewatch,"review":row.select(&sel("td.col-review a")).next().is_some(),"url":attr(row,"[data-target-link]","data-target-link").ok()}));
            Ok(())
        },
    )?;
    if !require_library_match
        && let Some(oldest) = array(&data["diary"])
            .iter()
            .map(|row| text(&row["date"]))
            .min()
    {
        ensure!(
            diary.iter().any(|row| text(&row["date"]) <= oldest),
            "public diary does not reach the oldest saved viewing"
        );
    }
    data["diary"] = json!(diary);
    println!(
        "{user}: {} films, {} entries",
        data["films"].as_object().unwrap().len(),
        ids.len()
    );
    Ok(())
}

fn member(user: &str) -> Result<V> {
    let mut data = match library(&format!("/{user}/films/")) {
        Err(err) if !has_snapshot(user)? => {
            eprintln!("{user}: {err}. Trying the alphabetical library.");
            library(&format!("/{user}/films/by/name/"))?
        }
        result => result?,
    };
    refresh_diary(user, &mut data, true)?;
    data["updated"] = json!(chrono::Utc::now().to_rfc3339());
    Ok(data)
}
pub fn members(users: &[&str]) -> Result<()> {
    for user in users {
        let data = member(user)?;
        save(user, &data)?;
    }
    Ok(())
}
fn metadata(doc: &Html) -> Result<V> {
    let raw = doc
        .select(&sel("script[type='application/ld+json']"))
        .next()
        .context("missing film JSON")?
        .inner_html();
    let obj: V = serde_json::from_str(
        &raw[raw.find('{').context("JSON start")?..=raw.rfind('}').context("JSON end")?],
    )?;
    let minutes = doc.select(&sel(".text-footer")).next().and_then(|e| {
        e.text()
            .collect::<String>()
            .split_whitespace()
            .next()?
            .parse::<u32>()
            .ok()
    });
    let mut out = json!({"poster":obj["image"],"minutes":minutes,"average":obj["aggregateRating"]["ratingValue"],"people":{}});
    for (field, key) in [
        ("Directors", "director"),
        ("Cast", "actor"),
        ("Studios", "productionCompany"),
    ] {
        let mut names = vec![];
        for p in array(&obj[key]) {
            let name = text(&p["name"]);
            names.push(name);
            if key != "productionCompany"
                && let Some(url) = text(&p["sameAs"]).strip_prefix("https://letterboxd.com/")
            {
                out["people"][name] = json!(format!("/{url}"));
            }
        }
        out[field] = json!(names);
    }
    for (field, prefix) in [
        ("Genres", "films/genre"),
        ("Countries", "films/country"),
        ("Languages", "films/language"),
        ("Themes", "films/theme"),
        ("MiniThemes", "films/mini-theme"),
        ("Writers", "writer"),
        ("Cinematography", "cinematography"),
        ("Composers", "composer"),
        ("Editors", "editor"),
    ] {
        let mut vals = vec![];
        for a in doc.select(&sel(&format!("[id^='tab-panel-'] a[href^='/{prefix}/']"))) {
            let name = a.text().collect::<String>().trim().to_owned();
            if !vals.contains(&name) {
                vals.push(name);
            }
        }
        out[field] = json!(vals);
    }
    if let Ok(url) = attr(
        doc.root_element(),
        "a[href^='/films/in/'][href*='/by/release-earliest/']",
        "href",
    ) {
        out["collection"] = json!(url.split('/').nth(3));
        out["related"] = json!(
            doc.select(&sel("h2:has(a[href^='/films/in/']) + ul [data-item-slug]"))
                .filter_map(|a| a.attr("data-item-slug"))
                .collect::<Vec<_>>()
        );
    }
    out.as_object_mut()
        .unwrap()
        .append(enrich::details(doc)?.as_object_mut().unwrap());
    Ok(out)
}
fn list(url: &str) -> Result<V> {
    let mut items = BTreeSet::new();
    pages(
        url,
        "li.posteritem [data-item-slug],li.griditem [data-item-slug]",
        |_, row| {
            ensure!(
                items.insert(row.attr("data-item-slug").unwrap().to_string()),
                "duplicate list entry"
            );
            Ok(())
        },
    )?;
    Ok(json!(items))
}
pub fn sync(users: &[&str], require_refresh: bool) -> Result<()> {
    let mut full = Vec::new();
    let mut cat = read("catalogue")?;
    for &user in users {
        let saved = has_snapshot(user)?;
        match member(user) {
            Ok(m) => {
                if !fill_catalogue(&m, &mut cat)? {
                    ensure!(!require_refresh, "{user}: incomplete film metadata");
                    eprintln!(
                        "::warning::{user}: incomplete film metadata, deferring update until next sync"
                    );
                    continue;
                }
                save(user, &m)?;
                full.push(user);
            }
            Err(e) if !saved => {
                if require_refresh {
                    return Err(e).with_context(|| format!("{user}: first full import failed"));
                }
                eprintln!("::warning::{user}: first import deferred until next sync: {e}");
            }
            Err(e) => {
                eprintln!("Full library unavailable: {e}. Checking RSS.");
                let mut m = read(user)?;
                if let Err(e) = feed::refresh(user, &mut m) {
                    eprintln!("{user}: {e}. Checking the public diary.");
                    if let Err(e) = refresh_diary(user, &mut m, false) {
                        if require_refresh {
                            return Err(e)
                                .with_context(|| format!("{user}: no usable refresh source"));
                        }
                        eprintln!("::warning::{user}: keeping saved library: {e}");
                        continue;
                    }
                }
                if fill_catalogue(&m, &mut cat)? {
                    save(user, &m)?;
                } else {
                    ensure!(
                        !require_refresh,
                        "{user}: incomplete film metadata after diary refresh"
                    );
                    eprintln!(
                        "::warning::{user}: keeping saved library until film metadata is available"
                    );
                }
            }
        }
    }
    drop(cat);
    nano()?;
    for &user in users {
        if !full.contains(&user)
            && has_snapshot(user)?
            && let Err(e) = features::backfill(&[user])
        {
            eprintln!("{user}: list refresh failed: {e}");
        }
    }
    if full.is_empty() {
        return Ok(());
    }
    extras(&full)?;
    tags::refresh(&full)?;
    for user in full {
        if let Err(e) = features::showcase(&[user]) {
            eprintln!("{user}: keeping previous featured films: {e}");
        }
        if let Err(e) = features::friends(&[user]) {
            eprintln!("{user}: keeping previous friends rankings: {e}");
        }
    }
    if let Err(e) = recommendations(&published_users(users)?) {
        eprintln!("Keeping previous recommendations: {e}");
    }
    refresh_lists()
}

fn fill_catalogue(member: &V, cat: &mut V) -> Result<bool> {
    let needed = member["films"]
        .as_object()
        .context("missing films")?
        .keys()
        .filter(|slug| cat[*slug].is_null())
        .cloned()
        .collect::<Vec<_>>();
    let mut complete = true;
    for batch in needed.chunks(50) {
        let rows = parallel(batch, |slug| metadata(&get(&format!("/film/{slug}/"))?));
        println!("Loaded {} of {} films", rows.len(), batch.len());
        if rows.is_empty() {
            return Ok(false);
        }
        complete &= rows.len() == batch.len();
        for (slug, film) in rows {
            cat[slug] = film;
        }
        save("catalogue", cat)?;
    }
    Ok(complete)
}

pub fn missing(users: &[&str]) -> Result<()> {
    let mut cat = read("catalogue")?;
    for user in users {
        ensure!(
            fill_catalogue(&read(user)?, &mut cat)?,
            "missing film metadata for {user}"
        );
    }
    nano()
}
fn refresh_lists() -> Result<()> {
    let mut lists = read("lists")?;
    for entry in array(&load("lists.json")?) {
        let url = text(&entry[0]);
        match list(url) {
            Ok(items) => lists[url] = items,
            Err(e) => eprintln!("Keeping previous list {url}: {e}"),
        }
    }
    save("lists", &lists)
}

pub fn parallel<T: Send>(
    jobs: &[String],
    fetch: impl Fn(&str) -> Result<T> + Sync,
) -> Vec<(String, T)> {
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..5)
            .map(|offset| {
                let fetch = &fetch;
                scope.spawn(move || {
                    jobs.iter()
                        .skip(offset)
                        .step_by(5)
                        .filter_map(|s| match fetch(s) {
                            Ok(item) => Some((s.clone(), item)),
                            Err(e) => {
                                eprintln!("{s}: {e}");
                                None
                            }
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|t| t.join().unwrap())
            .collect()
    })
}

fn labels(doc: &Html) -> Result<Vec<String>> {
    let names = doc
        .select(&sel("h2 a[href^='/films/nanogenre/']"))
        .map(|a| a.text().collect::<String>().trim().to_owned())
        .collect::<Vec<_>>();
    ensure!(
        !names.is_empty()
            || doc
                .select(&sel("h3._sr-only"))
                .any(|a| a.text().any(|s| s.trim() == "Nanogenres")),
        "missing Nanogenres page"
    );
    Ok(names)
}
pub fn nano() -> Result<()> {
    let mut cat = read("catalogue")?;
    let mut jobs = vec![];
    for (slug, film) in cat.as_object_mut().unwrap() {
        if film.get("Nanogenres").is_none() {
            jobs.push(slug.clone());
        }
    }
    for (i, batch) in jobs.chunks(50).enumerate() {
        let results = parallel(batch, |s| labels(&get(&format!("/film/{s}/nanogenres/"))?));
        println!("batch {i}: {} of {}", results.len(), batch.len());
        for (slug, values) in results {
            cat[slug]["Nanogenres"] = json!(values);
        }
        save("catalogue", &cat)?;
    }
    Ok(())
}
pub fn portraits(users: &[&str]) -> Result<()> {
    let mut photos = read("portraits")?;
    let mut jobs = BTreeMap::new();
    for u in users {
        for entry in fs::read_dir(format!("_site/{u}"))? {
            let file = entry?.path();
            if !file.to_string_lossy().ends_with(".json") {
                continue;
            }
            let stats = load(file.to_str().unwrap())?;
            for key in ["Cast", "Directors"] {
                for p in array(&stats["ranked"][key]).iter().flat_map(array) {
                    let name = text(&p["name"]);
                    let path = text(&p["url"]);
                    if !path.is_empty() && photos.get(name).is_none() {
                        jobs.insert(path.to_owned(), name.to_owned());
                    }
                }
            }
        }
    }
    let urls = jobs.keys().cloned().collect::<Vec<_>>();
    for batch in urls.chunks(40) {
        for (url, img) in parallel(batch, |url| {
            let doc = get(url)?;
            ensure!(
                doc.select(&sel("body.screen-contributor")).next().is_some(),
                "unexpected contributor page"
            );
            Ok(
                attr(doc.root_element(), ".contributor-image img", "data-image")
                    .ok()
                    .map(str::to_owned),
            )
        }) {
            photos[&jobs[&url]] = json!(img);
        }
        save("portraits", &photos)?;
        println!("{} portraits", photos.as_object().unwrap().len());
    }
    Ok(())
}

// Serve thumbnails from Pages so readers never have to reach TMDB.
pub fn bundle_photos() -> Result<()> {
    let photos = read("portraits")?;
    fs::create_dir_all("_site/people")?;
    let files: BTreeSet<_> = photos
        .as_object()
        .unwrap()
        .values()
        .filter_map(|v| text(v).strip_prefix("https://image.tmdb.org/t/p/w500/"))
        .filter(|f| {
            f.ends_with(".jpg")
                && f.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-' || c == b'_')
        })
        .map(str::to_owned)
        .collect();
    let pending = files
        .iter()
        .filter(|f| !std::path::Path::new(&format!("_site/people/{f}")).exists())
        .cloned()
        .collect::<Vec<_>>();
    let saved = parallel(&pending, |file| {
        let out = Command::new("curl")
            .args([
                "-fsSL",
                "--retry",
                "2",
                "--max-time",
                "20",
                &format!("https://image.tmdb.org/t/p/w185/{file}"),
            ])
            .output()?;
        ensure!(
            out.status.success()
                && out.stdout.starts_with(&[255, 216, 255])
                && out.stdout.ends_with(&[255, 217]),
            "unavailable portrait"
        );
        fs::write(format!("_site/people/{file}"), out.stdout)?;
        Ok(())
    });
    let count = files.len() - pending.len() + saved.len();
    println!("{count}/{} portrait thumbnails ready", files.len());
    ensure!(count > 0 || files.is_empty(), "no portraits available");
    Ok(())
}

fn published(user: &str) -> Result<V> {
    let mut names = BTreeMap::new();
    pages(
        &format!("/{user}/lists/"),
        "article.list-summary h2.name a",
        |_, a| {
            names.insert(
                a.attr("href").context("list link")?.to_owned(),
                a.text().collect::<String>().trim().to_owned(),
            );
            Ok(())
        },
    )?;
    let urls = names.keys().cloned().collect::<Vec<_>>();
    let rows = parallel(&urls, |url| {
        let doc = get(url)?;
        let root = doc.root_element();
        let date = attr(root, ".published time, time[datetime]", "datetime")?
            .get(..10)
            .context("date")?;
        date.parse::<chrono::NaiveDate>()?;
        let likes = attr(root, "[data-like-count]", "data-like-count")
            .unwrap_or("0")
            .parse::<u64>()?;
        let mut list = features::list_details(&doc);
        list["date"] = json!(date);
        list["url"] = json!(url);
        list["title"] = json!(names[url]);
        list["likes"] = json!(likes);
        Ok(list)
    });
    ensure!(rows.len() == urls.len(), "incomplete lists");
    Ok(json!(rows.into_iter().map(|(_, v)| v).collect::<Vec<_>>()))
}
fn reviews(user: &str) -> Result<V> {
    let mut best = json!({});
    pages(
        &format!("/{user}/reviews/films/"),
        ".js-production-viewing",
        |_, row| {
            let Ok(date) = attr(row, "time[datetime]", "datetime") else {
                return Ok(());
            };
            let year = &date[..4];
            let likes = attr(row, "[data-likes-page]", "data-count")
                .unwrap_or("0")
                .parse::<u64>()?;
            if likes > best[year]["likes"].as_u64().unwrap_or(0) {
                let slug = attr(row, "[data-item-slug]", "data-item-slug")?;
                let url =
                    attr(row, "[data-likes-page]", "data-likes-page")?.trim_end_matches("likes/");
                best[year] = json!({"slug":slug,"url":url,"likes":likes});
            }
            Ok(())
        },
    )?;
    Ok(best)
}
fn activity(user: &str) -> Result<V> {
    let mut daily = json!({});
    let mut url = format!("/ajax/activity-pagination/{user}/");
    for _ in 0..30 {
        let doc = get(&url)?;
        let mut cursor = None;
        let mut page = BTreeMap::new();
        for row in doc.select(&sel("section[data-activity-id]")) {
            let id = row.attr("data-activity-id").unwrap();
            cursor = Some(id);
            let Some(summary) = row.select(&sel(".activity-summary")).next() else {
                continue;
            };
            let date = attr(row, "time", "datetime")?.get(..10).context("date")?;
            let action = summary
                .children()
                .filter_map(|n| n.value().as_text())
                .map(|x| x.trim())
                .find(|x| !x.is_empty())
                .unwrap_or("");
            let v = page.entry(date).or_insert_with(|| json!({}));
            if action.starts_with("liked") {
                v["likes"] = json!(v["likes"].as_u64().unwrap_or(0) + 1);
            } else if action.starts_with("added")
                && summary
                    .select(&sel("a[href$='/watchlist/']"))
                    .next()
                    .is_some()
                && let Ok(f) = attr(summary, "a.target", "href")
                && let Some(s) = f.strip_prefix("/film/")
            {
                v["added"][s.trim_matches('/')] = json!(true);
            }
        }
        for (date, v) in page {
            if daily[date].is_null() {
                daily[date] = json!({});
            }

            daily[date]["likes"] = json!(
                daily[date]["likes"].as_u64().unwrap_or_default()
                    + v["likes"].as_u64().unwrap_or_default()
            );
            if let Some(added) = v["added"].as_object() {
                for s in added.keys() {
                    daily[date]["added"][s] = json!(true);
                }
            }
        }
        if doc.select(&sel(".js-pagination-end")).next().is_some() {
            break;
        }
        url = format!(
            "/ajax/activity-pagination/{user}/?after={}",
            cursor.context("activity cursor")?
        );
    }
    Ok(daily)
}
pub fn extras(users: &[&str]) -> Result<()> {
    for user in users {
        let key = format!("{user}-extras");
        let mut data = read(&key).unwrap_or(json!({}));
        for (field, result) in [("lists", published(user)), ("reviews", reviews(user))] {
            match result {
                Ok(v) => {
                    println!(
                        "{user} {field} {}",
                        array(&v).len() + v.as_object().map_or(0, |o| o.len())
                    );
                    data[field] = v;
                }
                Err(e) => eprintln!("{user} {field}: {e}"),
            }
        }
        save(&key, &data)?;
        if let Err(e) = events(&[user]) {
            eprintln!("{user} activity: {e}");
        }
    }
    Ok(())
}

pub fn events(users: &[&str]) -> Result<()> {
    for user in users {
        let key = format!("{user}-extras");
        let mut data = read(&key)?;
        let events = activity(user)?;
        for (day, v) in events.as_object().unwrap() {
            data["events"][day]["likes"] = json!(
                v["likes"]
                    .as_u64()
                    .max(data["events"][day]["likes"].as_u64())
            );
            for (slug, _) in v["added"].as_object().into_iter().flatten() {
                data["events"][day]["added"][slug] = json!(true);
            }
        }
        save(&key, &data)?;
    }
    Ok(())
}

pub fn recommendations(users: &[&str]) -> Result<()> {
    let members = users.iter().map(|u| read(u)).collect::<Result<Vec<_>>>()?;
    let years = members
        .iter()
        .flat_map(|m| array(&m["diary"]))
        .map(|d| text(&d["date"])[..4].to_owned())
        .collect::<BTreeSet<_>>();
    let mut pool = read("recommendations").unwrap_or(json!({}));
    let cat = read("catalogue")?;
    for year in years.into_iter().rev() {
        let Ok(doc) = get(&format!(
            "/csi/films/films-browser-list/year/{year}/by/rating/?esiAllowFilters=true"
        )) else {
            continue;
        };
        let order = doc
            .select(&sel("li.posteritem [data-item-slug]"))
            .filter_map(|a| a.attr("data-item-slug"))
            .collect::<Vec<_>>();
        let needed = members
            .iter()
            .flat_map(|m| {
                order
                    .iter()
                    .copied()
                    .filter(|s| m["films"].get(*s).is_none())
                    .take(16)
            })
            .collect::<BTreeSet<_>>();
        let missing = needed
            .iter()
            .filter(|s| cat[**s].is_null() && pool[year.as_str()]["films"][**s].is_null())
            .map(|s| s.to_string())
            .collect::<Vec<_>>();
        let mut films = json!({});
        for s in &needed {
            let src = if cat[*s].is_null() {
                &pool[year.as_str()]["films"][*s]
            } else {
                &cat[*s]
            };
            if src["poster"].is_string() {
                films[*s] = json!({"poster":src["poster"],"average":src["average"]});
            }
        }
        for (slug, v) in parallel(&missing, |s| metadata(&get(&format!("/film/{s}/"))?)) {
            films[slug] = json!({"poster":v["poster"],"average":v["average"]});
        }
        let mut ranked = vec![];
        for item in doc.select(&sel("li.posteritem")) {
            let slug = attr(item, "[data-item-slug]", "data-item-slug")?;
            if films[slug]["poster"].is_string() {
                films[slug]["title"] = json!(attr(item, "img", "alt")?);
                ranked.push(slug.to_string());
            }
        }
        println!("{year}: {} recommendations", ranked.len());
        if !ranked.is_empty() {
            pool[year.as_str()] = json!({"films":films,"order":ranked});
            save("recommendations", &pool)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_movie_and_collection() {
        let doc = Html::parse_document(
            r#"<script type="application/ld+json">/* <![CDATA[ */{"image":"poster","actor":[{"name":"A","sameAs":"https://letterboxd.com/actor/a/"}]} /* ]]> */</script><p class="text-footer">90&nbsp;mins</p><h2><a href="/films/in/a-collection/by/release-earliest/size/large/">Related Films</a></h2><ul><li data-item-slug="b"></li></ul>"#,
        );
        let film = metadata(&doc).unwrap();
        assert_eq!(film["minutes"], 90);
        assert_eq!(film["related"], json!(["b"]));
        assert_eq!(film["people"]["A"], "/actor/a/");
    }
    #[test]
    fn half_stars() {
        let doc = Html::parse_fragment("<span class='rating rated-7'></span>");
        assert_eq!(rating(doc.root_element()), Some(3.5));
    }

    #[test]
    fn nanogenres_are_not_mini_themes() {
        let doc = Html::parse_document(
            r#"<h2><a href="/films/mini-theme/a/">Mini</a></h2>
        <h2><a href="/films/nanogenre/a-b-c/by/best-match/">A, B, C</a></h2>"#,
        );
        assert_eq!(labels(&doc).unwrap(), ["A, B, C"]);
        assert!(labels(&Html::parse_document("<html>challenge</html>")).is_err());
    }
}
