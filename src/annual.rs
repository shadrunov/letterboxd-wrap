use super::*;
use chrono::{Datelike, Days, NaiveDate, Utc};

fn bars(counts: &[usize]) -> Vec<V> {
    let peak = counts.iter().copied().max().unwrap_or(0).max(1);
    counts
        .iter()
        .map(|n| json!({"n":n,"height":100.* *n as f64/peak as f64}))
        .collect()
}
fn activity(start: NaiveDate, end: NaiveDate, items: &[&V]) -> Result<V> {
    let week = |d: NaiveDate| (d.ordinal0() + start.weekday().num_days_from_monday()) as usize / 7;
    let mut weeks = vec![0; week(end) + 1];
    let mut months = [0; 12];
    let mut days = [0; 7];
    for item in items {
        let d = text(&item["date"]).parse::<NaiveDate>()?;
        weeks[week(d)] += 1;
        months[d.month0() as usize] += 1;
        days[d.weekday().num_days_from_monday() as usize] += 1;
    }
    let mut columns = bars(&weeks);
    let mut first = start;
    for col in &mut columns {
        let last = (first + Days::new(6 - first.weekday().num_days_from_monday() as u64)).min(end);
        col["range"] = if first.month() == last.month() {
            json!(format!("{}—{}", first.format("%b %-d"), last.day()))
        } else {
            json!(format!(
                "{}—{}",
                first.format("%b %-d"),
                last.format("%b %-d")
            ))
        };
        first = last + Days::new(1);
    }
    let today = Utc::now().date_naive().clamp(start, end);
    let n = items.len() as f64;
    let avg = |d: f64| format!("{:.1}", n / d).trim_end_matches(".0").to_owned();
    Ok(
        json!({"weeks":columns,"months":bars(&months),"days":bars(&days),"count":items.len(),"month":avg(today.month() as f64),"week":avg(if today==end{52.}else{(today.ordinal() as f64/7.).max(1.)})}),
    )
}

pub fn calendar(year: &str, counts: &BTreeMap<NaiveDate, usize>) -> Result<V> {
    let start = format!("{year}-01-01").parse::<NaiveDate>()?;
    let today = Utc::now().date_naive();
    let months = (1..=12)
        .map(|month| {
            let first = start.with_month(month).unwrap();
            let days = first
                .iter_days()
                .take_while(|date| date.month() == month)
                .map(|date| {
                    let n = counts.get(&date).copied().unwrap_or_default();
                    json!({
                        "number": date.day(),
                        "label": date.format("%A, %B %-d").to_string(),
                        "path": date.format("%Y/%-m/%-d/").to_string(),
                        "n": n,
                        "level": n.min(4),
                        "future": date > today && n == 0
                    })
                })
                .collect::<Vec<_>>();
            json!({
                "name": first.format("%B").to_string(),
                "offset": first.weekday().num_days_from_monday(),
                "days": days
            })
        })
        .collect::<Vec<_>>();
    Ok(json!(months))
}

fn new_territory(member: &V, cat: &V, start: NaiveDate, end: NaiveDate) -> Result<V> {
    let mut first_by_country = BTreeMap::new();
    for row in array(&member["diary"]) {
        let slug = text(&row["slug"]);
        let date = text(&row["date"]).parse::<NaiveDate>()?;
        for country in array(&cat[slug]["Countries"]).iter().filter_map(V::as_str) {
            let first = first_by_country.entry(country).or_insert((date, slug));
            *first = (*first).min((date, slug));
        }
    }

    let mut discoveries = BTreeMap::<_, Vec<_>>::new();
    for (country, (date, slug)) in first_by_country {
        if (start..=end).contains(&date) {
            discoveries.entry((date, slug)).or_default().push(country);
        }
    }
    Ok(json!(
        discoveries
            .into_iter()
            .take(3)
            .map(|((date, slug), countries)| {
                json!({
                    "slug": slug,
                    "countries": countries,
                    "date": date.format("%B %-d").to_string(),
                    "path": date.format("%Y/%-m/%-d/").to_string()
                })
            })
            .collect::<Vec<_>>()
    ))
}

pub fn report(m: &V, year: &str, films: &V, cat: &V, minutes: u64) -> Result<V> {
    let start = format!("{year}-01-01").parse::<NaiveDate>()?;
    let end = format!("{year}-12-31").parse::<NaiveDate>()?;
    let select = |v: &&V| text(&v["date"]).starts_with(year);
    let entries = array(&m["diary"]).iter().filter(select).collect::<Vec<_>>();
    let extra = &m["extras"];
    let lists = array(&extra["lists"])
        .iter()
        .filter(select)
        .collect::<Vec<_>>();
    let mut dates = BTreeSet::new();
    let (mut likes, mut added) = (0, 0);
    let mut watched = BTreeSet::new();
    let mut diary = BTreeMap::<_, BTreeSet<_>>::new();
    for entry in array(&m["diary"]) {
        diary
            .entry(text(&entry["slug"]))
            .or_default()
            .insert(text(&entry["date"]));
    }
    for (date, v) in extra["events"].as_object().into_iter().flatten() {
        let in_year = date.starts_with(year);
        if in_year {
            dates.insert(date);
            likes += v["likes"].as_u64().unwrap_or_default();
        }
        for (slug, _) in v["added"].as_object().into_iter().flatten() {
            if in_year {
                added += 1;
            }
            if let Some(logs) = diary.get(slug.as_str())
                && let Some(first) = logs.range(date.as_str()..).next()
                && first.starts_with(year)
            {
                watched.insert(slug);
            }
        }
    }
    let coverage = dates.first().zip(dates.last()).map(|(first, last)| {
        format!(
            "Activity dates recorded · {}|{first} to {last}",
            dates.len()
        )
    });
    let partial = |n: usize| {
        if n == 0 {
            "—".to_string()
        } else {
            n.to_string()
        }
    };
    let mut marks = vec![];
    let mut spread = [0; 10];
    let mut daily_releases = BTreeMap::<_, BTreeSet<_>>::new();
    let (mut reviews, mut rewatches, mut premieres) = (0, 0, 0);
    let mut grid = vec![];
    let mut seen = BTreeSet::new();
    for e in &entries {
        let slug = text(&e["slug"]);
        if seen.insert(slug) {
            grid.push(slug);
        }
    }
    for (i, e) in entries.iter().rev().enumerate() {
        let d = text(&e["date"]).parse::<NaiveDate>()?;
        let slug = text(&e["slug"]);
        if let Some(release_year) = films[slug]["year"].as_i64() {
            daily_releases
                .entry(d)
                .or_default()
                .insert((release_year, slug));
        }
        if e["review"] == true {
            reviews += 1;
        }
        if e["rewatch"] == true {
            rewatches += 1;
        }
        if films[slug]["year"] == start.year() {
            premieres += 1;
        }
        if let Some(r) = e["rating"].as_f64()
            && (0.5..=5.).contains(&r)
        {
            spread[(r * 2.) as usize - 1] += 1;
        }
        let mut mark = |label: String| {
            marks.push(json!({"label":label,"date":d.format("%b %-d").to_string(),"slug":slug,"url":e["url"]}))
        };
        if i == 0 {
            mark("First film".into());
        }
        if i + 1 == entries.len() {
            mark(
                if end < Utc::now().date_naive() {
                    "Last film"
                } else {
                    "Latest film"
                }
                .into(),
            );
        }
        if (i + 1).is_multiple_of(if entries.len() >= 1000 { 100 } else { 50 }) {
            mark(if i + 1 >= 1000 {
                format!("{},{:03}th", (i + 1) / 1000, (i + 1) % 1000)
            } else {
                format!("{}th", i + 1)
            });
        }
    }
    marks.sort_by_key(|v| text(&v["label"]).ends_with("th"));
    let double_feature = daily_releases
        .iter()
        .filter(|(_, titles)| titles.len() > 1)
        .map(|(date, titles)| {
            let &(oldest_year, oldest) = titles.first().unwrap();
            let &(newest_year, newest) = titles.last().unwrap();
            (newest_year - oldest_year, date, [oldest, newest])
        })
        .max_by_key(|(gap, date, _)| (*gap, *date))
        .map(|(gap, date, pair)| {
            json!({
                "films": pair,
                "gap": gap,
                "date": date.format("%B %-d").to_string(),
                "path": date.format("%Y/%-m/%-d/").to_string()
            })
        });
    let mut extremes = vec![];
    for (key, high, low) in [
        ("average", "Highest average", "Lowest average"),
        ("votes", "Most popular", "Most obscure"),
        ("released", "Newest", "Oldest"),
        ("minutes", "Longest", "Shortest"),
    ] {
        let mut values = grid
            .iter()
            .filter_map(|s| {
                let v = &cat[*s][key];
                let n = if key == "released" {
                    text(v).parse::<NaiveDate>().ok()?.num_days_from_ce() as f64
                } else {
                    v.as_f64()?
                };
                Some((n, *s, v))
            })
            .collect::<Vec<_>>();
        values.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (label, row) in [(high, values.last()), (low, values.first())] {
            if let Some((_, slug, v)) = row {
                let score = if matches!(key, "average" | "votes") {
                    cat[*slug]["average"].as_f64().map(|n| format!("{n:.1}"))
                } else {
                    None
                };
                let detail = match key {
                    "released" => text(v)
                        .parse::<NaiveDate>()?
                        .format("%-d %B %Y")
                        .to_string(),
                    "minutes" => format!("{v} minute{}", if *v == 1 { "" } else { "s" }),
                    _ => String::new(),
                };
                extremes.push(json!({"label":label,"slug":slug,"score":score,"detail":detail}));
            }
        }
    }
    let n = entries.len();
    let film_count = grid.len();
    let list_count = if extra["lists"].is_array() {
        json!(lists.len())
    } else {
        json!("—")
    };
    let totals = json!([
        [film_count, if film_count == 1 { "Film" } else { "Films" }],
        [
            n,
            if n == 1 {
                "Diary Entry"
            } else {
                "Diary Entries"
            }
        ],
        [reviews, if reviews == 1 { "Review" } else { "Reviews" }],
        [list_count, if lists.len() == 1 { "List" } else { "Lists" }],
        [partial(likes as usize), "Likes"],
        [(minutes + 30) / 60, "Hours"]
    ]);
    Ok(
        json!({"coverage":coverage,"totals":totals,"current":start.year()==Utc::now().year(),"activity":[activity(start,end,&entries)?,activity(start,end,&lists)?],"marks":marks,"spread":bars(&spread),"added":partial(added),"watched":partial(watched.len()),"pies":[[format!("{year} Premieres"),"Older",premieres,n-premieres],["Watches","Re-watches",n-rewatches,rewatches],["Reviewed","Not Reviewed",reviews,n-reviews]],"grid":grid,"extremes":extremes,"review":extra["reviews"][year],"list":lists.iter().max_by_key(|v|v["likes"].as_u64()).filter(|v|v["likes"].as_u64().unwrap_or(0)>0),"double_feature":double_feature,"new_territory":new_territory(m,cat,start,end)?}),
    )
}

#[test]
fn partial_weeks_and_rewatches() {
    let m = json!({"diary":[
 {"slug":"a","date":"2026-01-05","rating":4.5,"review":true,"rewatch":true},
 {"slug":"a","date":"2026-01-04","rating":3.0,"rewatch":true},
 {"slug":"b","date":"2025-12-31","review":true}],
 "extras":{"lists":[{"date":"2026-01-02"},{"date":"2025-09-11"}],"events":{"2026-01-01":{"likes":3,"added":{"a":true}}}}});
    let s = report(
        &m,
        "2026",
        &json!({"a":{"year":2026,"rating":4.5}}),
        &json!({}),
        150,
    )
    .unwrap();
    assert_eq!(
        s["totals"],
        json!([
            [1, "Film"],
            [2, "Diary Entries"],
            [1, "Review"],
            [1, "List"],
            ["3", "Likes"],
            [3, "Hours"]
        ])
    );
    assert_eq!(s["activity"][0]["weeks"][0]["n"], 1);
    assert_eq!(s["activity"][0]["weeks"][1]["n"], 1);
    assert_eq!(s["activity"][0]["days"][6]["n"], 1);
    assert_eq!(s["activity"][1]["weeks"][0]["n"], 1);
    assert_eq!(s["spread"][8]["n"], 1);
    assert_eq!(s["grid"], json!(["a"]));
    assert_eq!(s["marks"][0]["date"], "Jan 4");
    assert_eq!(s["watched"], "1");
    assert_eq!(s["pies"][1], json!(["Watches", "Re-watches", 0, 2]));
    assert!(s["double_feature"].is_null());
}

#[test]
fn new_territory_groups_countries_and_limits_the_earliest_films() {
    let member = json!({"diary":[
        {"slug":"a","date":"2025-01-03"},
        {"slug":"b","date":"2024-01-01"},
        {"slug":"e","date":"2025-01-06"},
        {"slug":"d","date":"2025-01-05"},
        {"slug":"c","date":"2025-01-04"},
        {"slug":"a","date":"2026-01-01"}
    ]});
    let cat = json!({
        "a":{"Countries":["Japan","Poland","Italy"]},
        "b":{"Countries":["Japan"]},
        "c":{"Countries":["Canada"]},
        "d":{"Countries":["Senegal"]},
        "e":{"Countries":["Iceland"]}
    });
    let territory = |year| {
        new_territory(
            &member,
            &cat,
            NaiveDate::from_ymd_opt(year, 1, 1).unwrap(),
            NaiveDate::from_ymd_opt(year, 12, 31).unwrap(),
        )
        .unwrap()
    };
    let discovered = territory(2025);
    assert_eq!(array(&discovered).len(), 3);
    assert_eq!(
        discovered[0],
        json!({"slug":"a","countries":["Italy","Poland"],"date":"January 3","path":"2025/1/3/"})
    );
    assert_eq!(discovered[1]["slug"], "c");
    assert_eq!(discovered[2]["slug"], "d");
    assert_eq!(territory(2026), json!([]));
}

#[test]
fn double_feature_uses_widest_release_gap_on_a_single_day() {
    let member = json!({"diary":[
        {"slug":"a","date":"2024-01-03"},
        {"slug":"a","date":"2024-01-03","rewatch":true},
        {"slug":"b","date":"2024-01-03"},
        {"slug":"c","date":"2024-01-03"},
        {"slug":"unknown","date":"2024-01-03"},
        {"slug":"b","date":"2024-01-05"},
        {"slug":"d","date":"2024-01-05"}
    ]});
    let films = json!({"a":{"year":1940},"b":{"year":1990},"c":{"year":2010},"d":{"year":2024}});
    let result = report(&member, "2024", &films, &json!({}), 0).unwrap();
    assert_eq!(
        result["double_feature"],
        json!({"films":["a","c"],"gap":70,"date":"January 3","path":"2024/1/3/"})
    );
}

#[test]
fn incomplete_activity_and_cross_year_watchlist() {
    let m = json!({"diary":[
    {"slug":"a","date":"2025-01-03"},
    {"slug":"a","date":"2026-03-04"},
    {"slug":"b","date":"2024-02-01"},
    {"slug":"b","date":"2025-01-01"}],
    "extras":{"events":{
      "2024-12-30":{"added":{"a":true}},
      "2025-01-01":{"added":{"b":true}}
    }}});
    let annual = |year| report(&m, year, &json!({}), &json!({}), 0).unwrap();
    let first = annual("2024");
    assert_eq!(first["watched"], "—");
    let second = annual("2025");
    assert_eq!(second["watched"], "2");
    assert_eq!(second["added"], "1");
    let last = annual("2026");
    assert_eq!(last["watched"], "—");
}
