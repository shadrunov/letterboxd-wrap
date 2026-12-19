use super::*;
use chrono::Datelike;
fn ratings(path: &str) -> Result<BTreeMap<String, (f64, String)>> {
    let mut url = path.to_owned();
    let mut films = BTreeMap::new();
    for n in 2.. {
        let doc = get(&url)?;
        ensure!(
            doc.select(&sel("body"))
                .next()
                .is_some_and(|b| b.attr("class").unwrap_or("").contains("films"))
                || doc.select(&sel("li.griditem")).next().is_some(),
            "unexpected profile"
        );
        for row in doc.select(&sel("li.griditem")) {
            if let Some(r) = rating(row) {
                films.insert(
                    attr(row, "[data-item-slug]", "data-item-slug")?.to_owned(),
                    (r, attr(row, "img", "alt")?.to_owned()),
                );
            }
        }
        let Some(next) = doc.select(&sel("a.next")).next() else {
            break;
        };
        url = format!("{path}page/{n}/");
        ensure!(next.attr("href") == Some(&url), "unexpected next page");
    }
    Ok(films)
}
fn covers(slugs: &[String], cat: &V, cache: &mut V) {
    let jobs = slugs
        .iter()
        .filter(|s| !cache[*s].is_string() && !cat[*s]["poster"].is_string())
        .cloned()
        .collect::<Vec<_>>();
    for slug in slugs {
        if cat[slug]["poster"].is_string() {
            cache[slug] = cat[slug]["poster"].clone();
        }
    }
    for (slug, img) in parallel(&jobs, |s| {
        Ok(metadata(&get(&format!("/film/{s}/"))?)?["poster"].clone())
    }) {
        cache[slug] = img;
    }
}
pub fn friends(users: &[&str]) -> Result<()> {
    let cat = read("catalogue")?;
    for user in users {
        let mut following = BTreeSet::new();
        pages(
            &format!("/{user}/following/"),
            ".js-follow-button-wrapper[data-username]",
            |_, row| {
                following.insert(row.attr("data-username").unwrap().to_lowercase());
                Ok(())
            },
        )?;
        let key = format!("{user}-friends");
        let mut out = read(&key).unwrap_or(json!({}));
        let m = read(user)?;
        let years = array(&m["diary"])
            .iter()
            .map(|d| &text(&d["date"])[..4])
            .collect::<BTreeSet<_>>();
        for y in years.into_iter().rev() {
            if out[y].is_object() && y.parse::<i32>()? < chrono::Utc::now().year() - 1 {
                continue;
            }
            let jobs = following
                .iter()
                .map(|u| format!("/{u}/films/year/{y}/"))
                .collect::<Vec<_>>();
            let rows = parallel(&jobs, ratings);
            let mut scores = BTreeMap::new();
            for (_, films) in &rows {
                for (slug, (score, title)) in films {
                    let item = scores.entry(slug).or_insert((0., 0usize, title));
                    item.0 += score;
                    item.1 += 1;
                }
            }
            let mut ranked = scores
                .into_iter()
                .filter(|(_, (_, n, _))| n * 10 >= jobs.len())
                .map(|(slug, (sum, n, title))| (slug, sum / n as f64, n, title))
                .collect::<Vec<_>>();
            ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then(b.2.cmp(&a.2)));
            println!(
                "{user} {y}: {}/{} profiles, {} eligible",
                rows.len(),
                jobs.len(),
                ranked.len()
            );
            if rows.len() != jobs.len() {
                continue;
            }
            ranked.truncate(12);
            let mut cache = json!({});
            for f in array(&out[y]["films"]) {
                cache[text(&f["slug"])] = f["poster"].clone();
            }
            covers(
                &ranked.iter().map(|r| r.0.clone()).collect::<Vec<_>>(),
                &cat,
                &mut cache,
            );
            let cards=ranked.iter().map(|(s,r,n,t)|json!({"slug":s,"title":t,"average":format!("{r:.2}"),"count":n,"poster":cache[*s]})).collect::<Vec<_>>();
            out[y] = json!({"profiles":rows.len(),"following":jobs.len(),"films":cards});
            save(&key, &out)?;
        }
    }
    Ok(())
}

pub fn list_details(doc: &Html) -> V {
    let title = attr(doc.root_element(), "meta[name=description]", "content").unwrap_or("");
    let count = title
        .strip_prefix("A list of ")
        .and_then(|s| s.split_once(' '))
        .and_then(|(n, _)| n.replace(',', "").parse::<usize>().ok());
    let tag = doc
        .select(&sel("a[href*='/tag/top']"))
        .filter_map(|a| {
            a.attr("href")?
                .split_once("/tag/top")?
                .1
                .strip_suffix("/lists/")
        })
        .find(|y| y.len() == 4 && y.parse::<u16>().is_ok());
    let slugs = doc
        .select(&sel(
            ".posteritem [data-item-slug],.griditem [data-item-slug]",
        ))
        .filter_map(|a| a.attr("data-item-slug"))
        .take(if tag.is_some() { 20 } else { 5 })
        .collect::<Vec<_>>();
    json!({"films":slugs,"count":count,"tag":tag,"backdrop":attr(doc.root_element(),"[data-backdrop]","data-backdrop").ok()})
}
fn review(path: &str) -> Result<String> {
    let doc = get(path)?;
    let body = doc
        .select(&sel(".js-review .js-review-body, .js-review-body"))
        .next()
        .context("missing review")?;
    let full = body
        .select(&sel("p"))
        .map(|p| p.text().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n\n");
    ensure!(!full.is_empty(), "no text");
    Ok(if full.chars().count() > 280 {
        format!("{}…", full.chars().take(280).collect::<String>().trim_end())
    } else {
        full
    })
}
pub fn showcase(users: &[&str]) -> Result<()> {
    let cat = read("catalogue")?;
    for user in users {
        let m = read(user)?;
        let extra = read(&format!("{user}-extras"))?;
        let key = format!("{user}-features");
        let mut out = read(&key).unwrap_or(json!({}));
        let mut cache = json!({});
        let mut years = BTreeMap::<String, Vec<(&str, i32)>>::new();
        for d in array(&m["diary"]) {
            let y = &text(&d["date"])[..4];
            let slug = text(&d["slug"]);
            let rows = years.entry(y.to_string()).or_default();
            if !rows.iter().any(|r| r.0 == slug) {
                rows.push((slug, (d["rating"].as_f64().unwrap_or_default() * 2.) as i32));
            }
        }
        let review_paths = extra["reviews"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(_, r)| text(&r["url"]).to_owned())
            .collect::<Vec<_>>();
        for (url, excerpt) in parallel(&review_paths, review) {
            out["reviews"][url] = json!(excerpt);
        }
        let mut jobs = vec![];
        let mut top = json!({});
        for (y, mut rows) in years.into_iter().rev() {
            let list = array(&extra["lists"]).iter().find(|l| l["tag"] == y);
            rows.retain(|r| r.1 > 0);
            rows.sort_by_key(|r| std::cmp::Reverse(r.1));
            let mut block = if let Some(l) = list {
                l.clone()
            } else {
                if rows.len() < 2 {
                    continue;
                }
                json!({"title":format!("Highest rated in {y}"),"count":rows.len(),"url":format!("/{user}/diary/for/{y}/by/rating/"),"films":rows.iter().take(20).map(|r|r.0).collect::<Vec<_>>()})
            };
            let slug = text(&block["films"][0]).to_owned();
            if slug.is_empty() {
                continue;
            }
            if !block["backdrop"].is_string() {
                if out["top"][&y]["films"][0] == slug {
                    block["backdrop"] = out["top"][&y]["backdrop"].clone();
                }
                if !block["backdrop"].is_string() {
                    jobs.push(slug);
                }
            }
            top[&y] = block;
        }
        let backdrops = parallel(&jobs, |s| {
            let doc = get(&format!("/film/{s}/"))?;
            Ok(attr(doc.root_element(), "[data-backdrop]", "data-backdrop")?.to_owned())
        });
        for block in top.as_object_mut().unwrap().values_mut() {
            if let Some((_, img)) = backdrops.iter().find(|(s, _)| block["films"][0] == **s) {
                block["backdrop"] = json!(img);
            }
        }
        let needed = array(&extra["lists"])
            .iter()
            .filter(|l| l["likes"].as_u64().unwrap_or(0) > 0 || l["tag"].is_string())
            .flat_map(|l| array(&l["films"]))
            .map(|s| text(s).to_owned())
            .collect::<BTreeSet<_>>();
        for slug in &needed {
            cache[slug] = out["covers"][slug].clone();
        }
        covers(&needed.into_iter().collect::<Vec<_>>(), &cat, &mut cache);
        out["covers"] = cache;
        out["top"] = top;
        save(&key, &out)?;
    }
    Ok(())
}
pub fn backfill(users: &[&str]) -> Result<()> {
    for user in users {
        let key = format!("{user}-extras");
        let mut extra = read(&key)?;
        extra["lists"] = published(user)?;
        save(&key, &extra)?;
    }
    showcase(users)
}

#[test]
fn top_list_uses_tag_and_preserves_order() {
    let doc = Html::parse_document(
        r#"<meta name="description" content="A list of 30 films compiled on Letterboxd"><a href="/member/tag/top2025/lists/">top2025</a><ul><li class="posteritem"><div data-item-slug="z"></div></li><li class="posteritem"><div data-item-slug="a"></div></li></ul>"#,
    );
    let list = list_details(&doc);
    assert_eq!(list["tag"], "2025");
    assert_eq!(list["count"], 30);
    assert_eq!(list["films"], json!(["z", "a"]));
}
