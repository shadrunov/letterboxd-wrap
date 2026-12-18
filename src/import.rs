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
fn get(path: &str) -> Result<Html> {
    ensure!(path.starts_with('/'));
    sleep(Duration::from_millis(800));
    let out = Command::new(std::env::var("CURL_IMPERSONATE").unwrap_or("curl_chrome154".into()))
        .args([
            "-fsSL",
            "--max-time",
            "40",
            "--retry",
            "2",
            &format!("https://letterboxd.com{path}"),
        ])
        .output()?;
    ensure!(
        out.status.success(),
        "{path}: {} {} bytes {}",
        out.status,
        out.stdout.len(),
        String::from_utf8_lossy(&out.stderr)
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
        let doc = get(&url)?;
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
fn member(user: &str) -> Result<V> {
    let mut data = json!({"films":{},"diary":[]});
    pages(&format!("/{user}/films/"), "li.griditem", |root, row| {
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
    let mut ids = BTreeSet::new();
    pages(
        &format!("/{user}/diary/films/"),
        "tr.diary-entry-row",
        |_, row| {
            let slug = attr(row, "[data-item-slug]", "data-item-slug")?;
            let day = attr(row, ".daydate", "href")?
                .split("/for/")
                .nth(1)
                .context("date")?
                .trim_end_matches('/')
                .replace('/', "-");
            day.parse::<chrono::NaiveDate>()?;
            ensure!(
                ids.insert(row.attr("data-viewing-id").context("id")?.to_owned()),
                "duplicate viewing"
            );
            ensure!(!data["films"][slug].is_null(), "missing film: {slug}");
            let rewatch = !attr(row, "td.col-rewatch", "class")?.contains("icon-status-off");
            data["diary"]
                .as_array_mut()
                .unwrap()
                .push(json!({"slug":slug,"date":day,"rating":rating(row),"rewatch":rewatch}));
            Ok(())
        },
    )?;
    println!(
        "{user}: {} films, {} entries",
        data["films"].as_object().unwrap().len(),
        ids.len()
    );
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
    Ok(out)
}
pub fn portraits(users: &[&str]) -> Result<()> {
    let cat = read("catalogue")?;
    let mut photos = read("portraits").unwrap_or(json!({}));
    for u in users {
        let member = read(u)?;
        for key in ["Cast", "Directors"] {
            let mut counts = BTreeMap::new();
            for s in member["films"].as_object().unwrap().keys() {
                for p in array(&cat[s][key]) {
                    let name = text(p);
                    let path = text(&cat[s]["people"][name]);
                    if !path.is_empty() {
                        *counts.entry((name, path)).or_insert(0) += 1;
                    }
                }
            }
            let mut rows: Vec<_> = counts.into_iter().collect();
            rows.sort_by_key(|r| std::cmp::Reverse(r.1));
            for ((name, path), _) in rows.into_iter().take(15) {
                if photos.get(name).is_some() {
                    continue;
                }
                if let Ok(doc) = get(path) {
                    photos[name] = json!(
                        attr(doc.root_element(), ".contributor-image img", "data-image").ok()
                    );
                }
            }
            save("portraits", &photos)?;
        }
    }
    Ok(())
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
pub fn sync(users: &[&str]) -> Result<()> {
    let mut incremental = false;
    for u in users {
        match member(u) {
            Ok(m) => save(u, &m)?,
            Err(e) => {
                eprintln!("Full library unavailable: {e}. Checking RSS.");
                feed::refresh(u)?;
                incremental = true;
            }
        }
    }
    let mut cat = read("catalogue")?;
    for u in users {
        for slug in read(u)?["films"].as_object().unwrap().keys() {
            if cat[slug].is_null() {
                cat[slug] = metadata(&get(&format!("/film/{slug}/"))?)?;
            }
        }
    }
    save("catalogue", &cat)?;
    nano()?;
    if incremental {
        return Ok(());
    }
    portraits(users)?;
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

fn parallel<T: Send>(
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
        if film.get("MiniThemes").is_none() {
            film["MiniThemes"] = film
                .as_object_mut()
                .unwrap()
                .remove("Nanogenres")
                .unwrap_or(json!([]));
        }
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
pub fn faces(users: &[&str]) -> Result<()> {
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
                    if !path.is_empty() && photos[name].is_null() {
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
            Ok(attr(doc.root_element(), ".contributor-image img", "data-image")?.to_owned())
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
