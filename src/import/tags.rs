use super::*;
use std::cmp::Reverse;

fn tag_index(user: &str) -> Result<BTreeMap<String, String>> {
    let mut tags = BTreeMap::new();
    let prefix = format!("/{user}/tag/");
    let links = sel("[data-check-action='/ajax/tag/check/films/'] li > a[href]");
    pages(&format!("/{user}/tags/films/"), "body.tags", |_, body| {
        ensure!(
            body.attr("data-owner") == Some(user),
            "unexpected tag index"
        );
        for link in body.select(&links) {
            let slug = link
                .attr("href")
                .and_then(|path| path.strip_prefix(&prefix))
                .and_then(|path| path.strip_suffix("/films/"))
                .filter(|slug| !slug.is_empty() && !slug.contains('/'))
                .context("invalid film tag link")?;
            let slug: String = slug
                .bytes()
                .map(|byte| {
                    if byte.is_ascii_alphanumeric() || b"-._~%".contains(&byte) {
                        char::from(byte).to_string()
                    } else {
                        format!("%{byte:02X}")
                    }
                })
                .collect();
            let name = link.text().collect::<String>().trim().to_owned();
            ensure!(!name.is_empty(), "missing tag name");
            // Letterboxd can list different spellings that open the same tagged diary.
            tags.entry(slug).or_insert(name);
        }
        Ok(())
    })?;
    Ok(tags)
}

fn tagged_years(user: &str, path: &str) -> Result<BTreeMap<String, usize>> {
    let mut years = BTreeMap::new();
    let mut ids = BTreeSet::new();
    let entries = sel("tr.diary-entry-row");
    pages(path, "body.person-tagged.diary", |_, body| {
        ensure!(
            body.attr("data-owner") == Some(user),
            "unexpected tagged diary"
        );
        let mut rows = body.select(&entries).peekable();
        ensure!(
            rows.peek().is_some()
                || (ids.is_empty()
                    && body
                        .select(&sel(".filtered-message.empty-text"))
                        .next()
                        .is_some()),
            "missing tagged diary entries at {path}"
        );
        for row in rows {
            let id = row
                .attr("data-viewing-id")
                .context("missing tagged viewing ID")?;
            ensure!(
                ids.insert(id.to_owned()),
                "duplicate tagged viewing at {path}"
            );
            let date = diary_date(row)?;
            *years.entry(date[..4].to_owned()).or_default() += 1;
        }
        Ok(())
    })?;
    Ok(years)
}

fn annual_tags(user: &str) -> Result<V> {
    let tags = tag_index(user)?;
    println!("{user}: checking {} public film tags", tags.len());
    let mut years = BTreeMap::<_, Vec<_>>::new();
    for (slug, name) in tags {
        let diary = format!("/{user}/tag/{slug}/diary/");
        for (year, count) in tagged_years(user, &diary)? {
            let url = format!("{diary}for/{year}/");
            years
                .entry(year)
                .or_default()
                .push((count, name.clone(), url));
        }
    }
    Ok(json!(
        years
            .into_iter()
            .map(|(year, mut tags)| {
                tags.sort_by(|a, b| (Reverse(a.0), &a.1).cmp(&(Reverse(b.0), &b.1)));
                let ranked = tags
                    .into_iter()
                    .take(12)
                    .map(|(count, name, url)| json!({"name":name,"count":count,"url":url}))
                    .collect::<Vec<_>>();
                (year, ranked)
            })
            .collect::<BTreeMap<_, _>>()
    ))
}

pub fn refresh(users: &[&str]) -> Result<()> {
    for user in users {
        match annual_tags(user) {
            Ok(tags) => save(&format!("{user}-tags"), &tags)?,
            Err(error) => eprintln!("{user}: keeping saved tag counts: {error:#}"),
        }
    }
    Ok(())
}
