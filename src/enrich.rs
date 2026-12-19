use super::*;
use chrono::NaiveDate;
use scraper::{Html, Selector};

pub const ROLES: &[(&str, &str)] = &[
    ("Co-directors", "co-director"),
    ("Producers", "producer"),
    ("Writers", "writer"),
    ("Original writers", "original-writer"),
    ("Story", "story"),
    ("Casting", "casting"),
    ("Editors", "editor"),
    ("Cinematography", "cinematography"),
    ("Asst. directors", "assistant-director"),
    ("Add. directing", "additional-directing"),
    ("Exec. producers", "executive-producer"),
    ("Lighting", "lighting"),
    ("Camera operators", "camera-operator"),
    ("Add. photography", "additional-photography"),
    ("Production design", "production-design"),
    ("Art direction", "art-direction"),
    ("Set decoration", "set-decoration"),
    ("Special effects", "special-effects"),
    ("Visual effects", "visual-effects"),
    ("Title design", "title-design"),
    ("Stunts", "stunts"),
    ("Choreography", "choreography"),
    ("Composers", "composer"),
    ("Songs", "songs"),
    ("Sound", "sound"),
    ("Costume design", "costume-design"),
    ("Makeup", "makeup"),
    ("Hairstyling", "hairstyling"),
    ("Studios", "studio"),
];

pub fn details(doc: &Html) -> Result<V> {
    let raw = doc
        .select(&Selector::parse("script[type='application/ld+json']").unwrap())
        .next()
        .context("missing movie")?
        .inner_html();
    let obj: V = serde_json::from_str(
        &raw[raw.find('{').context("JSON start")?..=raw.rfind('}').context("JSON end")?],
    )?;
    let date = doc
        .select(&Selector::parse(".release-date-list .date").unwrap())
        .filter_map(|e| {
            NaiveDate::parse_from_str(e.text().collect::<String>().trim(), "%d %b %Y").ok()
        })
        .min();
    let mut out = json!({"released":date.map(|d|d.to_string()),"votes":obj["aggregateRating"]["ratingCount"],"links":{}});
    for e in doc.select(&Selector::parse("[id^='tab-panel-'] a[href]").unwrap()) {
        let url = e.attr("href").unwrap();
        let name = e.text().collect::<String>();
        let name = name.trim();
        let prefix = url.trim_start_matches('/').split('/').next().unwrap();
        let field = if let Some(rest) = url.strip_prefix("/films/") {
            match rest.split('/').next().unwrap() {
                "genre" => "Genres",
                "country" => "Countries",
                "language" => "Languages",
                "theme" | "mini-theme" => "Themes",
                _ => continue,
            }
        } else if let Some((key, _)) = ROLES.iter().find(|r| r.1 == prefix) {
            if out[*key].is_null() {
                out[*key] = json!([]);
            }
            out[*key].as_array_mut().unwrap().push(json!(name));
            key
        } else {
            continue;
        };
        out["links"][field][name] = json!(
            url.trim_start_matches("/films/")
                .trim_end_matches("by/best-match/")
                .trim_start_matches('/')
        );
    }
    Ok(out)
}
pub fn backfill() -> Result<()> {
    let mut cat = read("catalogue")?;
    let jobs = cat
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, v)| v.get("links").is_none())
        .map(|(k, _)| k.clone())
        .collect::<Vec<_>>();
    for batch in jobs.chunks(50) {
        let rows = import::parallel(batch, |slug| {
            details(&import::get(&format!("/film/{slug}/"))?)
        });
        println!("Film details: {} of {}", rows.len(), batch.len());
        for (slug, mut d) in rows {
            cat[slug]
                .as_object_mut()
                .unwrap()
                .append(d.as_object_mut().unwrap());
        }
        save("catalogue", &cat)?;
    }
    Ok(())
}
