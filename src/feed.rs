use super::*;
use std::process::Command;

pub fn refresh(user: &str) -> Result<()> {
    let output = Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            "30",
            "--retry",
            "2",
            &format!("https://letterboxd.com/{user}/rss/"),
        ])
        .output()?;
    ensure!(
        output.status.success(),
        "RSS unavailable for {user}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let mut m = read(user)?;
    let count = merge(&mut m, &String::from_utf8(output.stdout)?)?;
    println!("{user}: public feed caught up, {count} new entries");
    m["feed_checked"] = json!(chrono::Utc::now().format("%F").to_string());
    save(user, &m)
}

// The feed is newest first. Only append when the last saved viewing
// is still in the feed, so an outage cannot silently skip a page.
fn merge(member: &mut V, xml: &str) -> Result<usize> {
    let doc = roxmltree::Document::parse(xml)?;
    let latest = array(&member["diary"])
        .first()
        .context("need an initial diary")?;
    let mut pending = Vec::new();
    let mut matched = false;
    for item in doc.descendants().filter(|n| n.has_tag_name("item")) {
        let field = |key: &str| {
            item.children()
                .find(|n| n.is_element() && n.tag_name().name() == key)
                .and_then(|n| n.text())
        };
        let Some(date) = field("watchedDate") else {
            continue;
        };
        date.parse::<chrono::NaiveDate>()?;
        let slug = field("link")
            .and_then(|l| l.split_once("/film/"))
            .and_then(|(_, s)| s.split('/').next())
            .context("RSS film link")?;
        ensure!(!slug.is_empty());
        if latest["slug"] == slug && latest["date"] == date {
            matched = true;
            break;
        }
        ensure!(
            date >= text(&latest["date"]),
            "backdated entry requires full sync"
        );
        let rating = field("memberRating").map(str::parse::<f64>).transpose()?;
        let row = json!({"slug":slug,"date":date,"rating":rating,"url":field("link").and_then(|l|l.strip_prefix("https://letterboxd.com")),"review":field("guid").is_some_and(|s|s.starts_with("letterboxd-review-")),"rewatch":field("rewatch")==Some("Yes")});
        let film = json!({"title":field("filmTitle").context("RSS title")?,"year":field("filmYear").and_then(|y|y.parse::<u32>().ok()),"rating":rating,"liked":field("memberLike")==Some("Yes")});
        pending.push((slug, row, film));
    }
    ensure!(matched, "no RSS overlap, full sync required");
    let count = pending.len();
    for (slug, row, film) in pending.into_iter().rev() {
        member["films"][slug] = film;
        member["diary"].as_array_mut().unwrap().insert(0, row);
    }
    Ok(count)
}

#[test]
fn feed_requires_overlap_and_is_idempotent() {
    let mut m = json!({"films":{},"diary":[{"slug":"a","date":"2026-01-01"}]});
    let new = "<item><link>https://letterboxd.com/u/film/b/1/</link><watchedDate>2026-01-02</watchedDate><filmTitle>B &amp; C</filmTitle><memberRating>4.5</memberRating></item>";
    assert!(merge(&mut m, new).is_err());
    let xml = format!(
        "<rss>{new}<item><link>/u/film/a/</link><watchedDate>2026-01-01</watchedDate></item></rss>"
    );
    assert_eq!(merge(&mut m, &xml).unwrap(), 1);
    assert_eq!(merge(&mut m, &xml).unwrap(), 0);
    assert_eq!(m["films"]["b"]["title"], "B & C");
    assert_eq!(m["diary"][0]["rating"], 4.5);
}
