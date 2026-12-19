use super::*;
use chrono::Utc;

fn collect(user: &str, fetch: impl Fn(&str) -> Result<Html>) -> Result<V> {
    let base = format!("/{user}/watchlist/");
    let mut path = base.clone();
    let mut films = BTreeMap::new();
    let mut expected = None;
    for page in 1.. {
        let doc = fetch(&path)?;
        let count = doc
            .select(&sel(".js-watchlist-count"))
            .next()
            .context("missing watchlist size")?
            .text()
            .collect::<String>()
            .split_whitespace()
            .next()
            .context("missing count")?
            .replace(',', "")
            .parse::<usize>()?;
        ensure!(
            *expected.get_or_insert(count) == count,
            "watchlist size changed during import"
        );
        let before = films.len();
        for row in doc.select(&sel("li.griditem [data-item-slug]")) {
            let slug = row.attr("data-item-slug").context("missing slug")?;
            let id: V =
                serde_json::from_str(row.attr("data-postered-identifier").context("missing ID")?)?;
            let lid = id["lid"].as_str().context("missing Letterboxd ID")?;
            ensure!(
                !slug.is_empty()
                    && !lid.is_empty()
                    && films.insert(lid.to_owned(), slug.to_owned()).is_none(),
                "invalid or repeated film"
            );
        }
        let Some(next) = doc.select(&sel("a.next")).next() else {
            ensure!(
                films.len() == count,
                "got {} of {count} watchlist films",
                films.len()
            );
            return Ok(
                json!({"user":user, "captured_at":Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs,true), "films":films}),
            );
        };
        ensure!(
            films.len() > before && films.len() < count,
            "invalid watchlist page"
        );
        path = format!("{base}page/{}/", page + 1);
        ensure!(
            next.attr("href") == Some(path.as_str()),
            "unexpected next page"
        );
    }
    unreachable!()
}

pub fn archive(users: &[&str]) -> Result<()> {
    for user in users {
        let snapshot = match collect(user, get) {
            Ok(snapshot) => snapshot,
            Err(e) => {
                eprintln!("::warning::Keeping previous watchlist for {user}: {e:#}");
                continue;
            }
        };
        let year = &text(&snapshot["captured_at"])[..4];
        let folder = format!("watchlists/{year}");
        fs::create_dir_all(format!("data/{folder}"))?;
        save(&format!("{folder}/{user}"), &snapshot)?;
        println!(
            "{user}: archived {} films for {year}",
            snapshot["films"].as_object().unwrap().len()
        );
    }
    Ok(())
}

#[test]
fn validate_watchlist_pages() {
    let page = |id: &str, next: &str| {
        Html::parse_document(&format!(
            r#"
        <span class="js-watchlist-count">2&nbsp;titles</span>
        <li class="griditem"><div data-item-slug="film-{id}" data-postered-identifier='{{"lid":"{id}"}}'></div></li>{next}"#
        ))
    };
    let link = r#"<a class="next" href="/u/watchlist/page/2/">Older</a>"#;
    let fetch = |path: &str, id| {
        if path == "/u/watchlist/" {
            Ok(page("A", link))
        } else {
            Ok(page(id, ""))
        }
    };
    let snapshot = collect("u", |path| fetch(path, "B")).unwrap();
    assert_eq!(snapshot["films"], json!({"A":"film-A","B":"film-B"}));
    assert!(collect("u", |path| fetch(path, "A")).is_err());
    assert!(collect("u", |_| Ok(page("A", ""))).is_err());
    assert!(collect("u", |_| Ok(Html::parse_document("unavailable"))).is_err());
}
