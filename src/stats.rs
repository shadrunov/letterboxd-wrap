use super::*;
use chrono::{Datelike, NaiveDate};
use minijinja::{Environment, context};
use std::cmp::Reverse;

#[derive(Default)]
struct Group<'a> {
    films: Vec<&'a str>,
    rated: usize,
    sum: f64,
}
impl<'a> Group<'a> {
    fn add(&mut self, slug: &'a str, r: Option<f64>) {
        self.films.push(slug);
        if let Some(v) = r {
            self.rated += 1;
            self.sum += v;
        }
    }
    fn mean(&self) -> f64 {
        self.sum / self.rated.max(1) as f64
    }
}
fn streak(days: &BTreeMap<NaiveDate, usize>) -> usize {
    let weeks: BTreeSet<_> = days
        .keys()
        .map(|d| (d.num_days_from_ce() - 1) / 7)
        .collect();
    let (mut last, mut run, mut best) = (-2, 0, 0);
    for w in weeks {
        run = if w == last + 1 { run + 1 } else { 1 };
        best = best.max(run);
        last = w;
    }
    best
}
fn chart(groups: &BTreeMap<i64, Group>, ratings: bool) -> V {
    let first = *groups.keys().next().unwrap_or(&0);
    let last = *groups.keys().next_back().unwrap_or(&0);
    let max = if ratings {
        5.
    } else {
        groups.values().map(|g| g.films.len()).max().unwrap_or(1) as f64
    };
    json!(
        (first..=last)
            .map(|year| {
                let g = groups.get(&year);
                let count = g.map_or(0, |v| v.films.len());
                let val = if ratings {
                    g.map_or(0., Group::mean)
                } else {
                    count as f64
                };
                let label = if ratings {
                    format!("{val:.2} ★")
                } else {
                    format!("{count} films")
                };
                json!({"year":year,"height":(1000.*val/max).round()/10.,"label":label})
            })
            .collect::<Vec<_>>()
    )
}

const FIELDS: [&str; 12] = [
    "Genres",
    "Countries",
    "Languages",
    "Themes",
    "Nanogenres",
    "Cast",
    "Directors",
    "Writers",
    "Cinematography",
    "Composers",
    "Editors",
    "Studios",
];
fn rankings(groups: &BTreeMap<&str, Group>, field: &str, rated: bool, cat: &V) -> V {
    let min = match field {
        "Genres" | "Languages" | "Countries" => 4,
        _ => 3,
    };
    let mut rows: Vec<_> = groups
        .iter()
        .filter(|(_, g)| !rated || g.rated >= min)
        .collect();
    let value = |g: &Group| {
        if rated {
            g.mean()
        } else {
            g.films.len() as f64
        }
    };
    rows.sort_by(|a, b| {
        value(b.1)
            .total_cmp(&value(a.1))
            .then(b.1.films.len().cmp(&a.1.films.len()))
    });
    let max = rows.first().map_or(1., |r| value(r.1));
    json!(rows.into_iter().take(10).map(|(&name,g)|{
 let url=&cat[g.films[0]]["people"][name];
 json!({"name":name,"url":url,"count":g.films.len(),"value":if rated{format!("{:.2}",g.mean())}else{g.films.len().to_string()},"width":(100.*value(g)/max).round().max(2.)})
 }).collect::<Vec<_>>())
}
fn calculate(member: &V, cat: &V, year: &str, lists: &V) -> Result<V> {
    let library = member["films"].as_object().context("missing library")?;
    let mut days = BTreeMap::new();
    let mut diary = BTreeMap::<i64, Group>::new();
    let mut views = BTreeMap::new();
    let mut latest = BTreeMap::new();
    for row in array(&member["diary"]) {
        let date = text(&row["date"]);
        if !date.starts_with(year) {
            continue;
        }
        let day = date.parse::<NaiveDate>()?;
        let slug = text(&row["slug"]);
        *days.entry(day).or_insert(0) += 1;
        *views.entry(slug).or_insert(0usize) += 1;
        latest.entry(slug).or_insert(row["rating"].as_f64());
        diary
            .entry(if year.is_empty() {
                day.year() as i64
            } else {
                day.month() as i64
            })
            .or_default()
            .add(slug, None);
    }
    let mut films = json!({});
    let mut minutes = 0;
    let mut years = BTreeMap::<i64, Group>::new();
    let mut decades = BTreeMap::<i64, Group>::new();
    let mut groups = BTreeMap::<&str, BTreeMap<&str, Group>>::new();
    let mut sets = BTreeMap::<&str, BTreeSet<&str>>::new();
    let mut gaps = vec![];
    let mut unknown = 0;
    for (slug, f) in library {
        let s = slug.as_str();
        let r = if year.is_empty() {
            f["rating"].as_f64()
        } else if let Some(&v) = latest.get(s) {
            v
        } else {
            continue;
        };
        let info = &cat[s];
        if info["minutes"].is_null() {
            unknown += 1;
        }
        minutes += info["minutes"].as_u64().unwrap_or_default()
            * views.get(s).copied().unwrap_or(1) as u64;
        if let Some(y) = f["year"].as_i64() {
            years.entry(y).or_default().add(s, r);
            if r.is_some() {
                decades.entry(y / 10 * 10).or_default().add(s, r);
            }
        }
        if let (Some(a), Some(b)) = (r, info["average"].as_f64()) {
            gaps.push((s, a - b));
        }
        if let Some(key) = info["collection"].as_str() {
            let set = sets.entry(key).or_default();
            set.insert(s);
            set.extend(array(&info["related"]).iter().filter_map(V::as_str));
        }
        for key in FIELDS {
            let field = groups.entry(key).or_default();
            // The public Themes page includes broad and more specific themes.
            let extra = if key == "Themes" {
                array(&info["MiniThemes"])
            } else {
                &[]
            };
            let names = array(&info[key]).iter().chain(extra).filter_map(V::as_str);
            let limit = if key == "Languages" { 1 } else { usize::MAX };
            for name in names.take(limit).collect::<BTreeSet<_>>() {
                field.entry(name).or_default().add(s, r);
            }
        }
        films[s] = json!({"title":f["title"],"year":f["year"],"rating":r,"poster":info["poster"],"average":info["average"],"views":views.get(s)});
    }
    let n = films.as_object().unwrap().len();
    ensure!(n > 0, "empty library");
    let mut ranked = json!({});
    for (key, values) in &groups {
        ranked[*key] = json!([
            rankings(values, key, false, cat),
            rankings(values, key, true, cat)
        ]);
    }
    let mut top: Vec<_> = decades
        .into_iter()
        .filter(|(_, g)| g.rated >= if year.is_empty() { 10 } else { 3 })
        .collect();
    top.sort_by(|a, b| b.1.mean().total_cmp(&a.1.mean()));
    let best: Vec<_> = top
        .into_iter()
        .take(3)
        .map(|(y, mut g)| {
            g.films
                .sort_by_key(|s| Reverse((films[*s]["rating"].as_f64().unwrap() * 2.) as i32));
            g.films.truncate(20);
            json!({"year":y,"avg":format!("{:.2}",g.mean()),"films":g.films})
        })
        .collect();
    let mut repeated: Vec<_> = views.iter().filter(|(_, v)| **v > 1).collect();
    repeated.sort_by_key(|(_, v)| Reverse(**v));
    let repeated: Vec<_> = repeated.iter().take(36).map(|r| r.0).collect();
    gaps.sort_by(|a, b| a.1.total_cmp(&b.1));
    let low: Vec<_> = gaps
        .iter()
        .filter(|v| v.1 < 0.)
        .take(12)
        .map(|v| v.0)
        .collect();
    let high: Vec<_> = gaps
        .iter()
        .rev()
        .filter(|v| v.1 > 0.)
        .take(12)
        .map(|v| v.0)
        .collect();
    let countries: BTreeMap<_, _> = groups["Countries"]
        .iter()
        .map(|(k, g)| (k, g.films.len()))
        .collect();
    let mut progress = vec![];
    for entry in array(&load("lists.json")?) {
        let url = text(&entry[0]);
        let title = text(&entry[1]);
        let all = array(&lists[url]);
        if all.is_empty() {
            continue;
        }
        let count = all.iter().filter(|s| films.get(text(s)).is_some()).count();
        progress.push(json!({"name":title,"url":url,"seen":count,"total":all.len(),"percent":count*100/all.len()}));
    }
    let mut collections = vec![];
    for (key, set) in sets {
        let mut watched: Vec<_> = set
            .iter()
            .copied()
            .filter(|s| films.get(*s).is_some())
            .collect();
        if set.len() < 3 || watched.len() + 1 < set.len() {
            continue;
        }
        watched.sort_by_key(|s| films[*s]["year"].as_i64());
        collections.push(json!({"key":key,"name":key.replace('-', " "),"seen":watched.len(),"total":set.len(),"films":watched.into_iter().take(3).collect::<Vec<_>>()}));
    }
    collections.sort_by_key(|c| Reverse(c["seen"].as_u64()));
    let totals = json!([
        [n, "Films"],
        [(minutes + 30) / 60, "Hours"],
        [groups["Directors"].len(), "Directors"],
        [countries.len(), "Countries"],
        [format!("{}w", streak(&days)), "Longest Streak"],
        [days.values().filter(|&&n| n >= 2).count(), "2+ Film Days"]
    ]);
    Ok(
        json!({"totals":totals,"unknown":unknown,"charts":[chart(&years,false),chart(&years,true),chart(&diary,false)],"decades":best,"ranked":ranked,"countries":countries,"progress":progress,"collections":collections,"posters":[repeated,high,low],"films":films}),
    )
}
pub fn build(users: &[&str]) -> Result<()> {
    let cat = read("catalogue")?;
    let lists = read("lists")?;
    let mut photos = read("portraits")?;
    for photo in photos.as_object_mut().context("portrait map")?.values_mut() {
        if let Some(name) = text(photo).rsplit('/').next()
            && !name.is_empty()
            && std::path::Path::new(&format!("_site/people/{name}")).is_file()
        {
            *photo = json!(format!("../people/{name}"));
        }
    }
    let world = load("world.json")?;
    fs::create_dir_all("_site")?;
    for f in fs::read_dir("static")? {
        let f = f?;
        fs::copy(f.path(), std::path::Path::new("_site").join(f.file_name()))?;
    }
    let mut env = Environment::new();
    env.add_template("page.html", include_str!("../page.html"))?;
    env.add_template("pattern.html", include_str!("../pattern.html"))?;
    for user in users {
        let m = read(user)?;
        let dates: BTreeSet<_> = array(&m["diary"])
            .iter()
            .map(|v| &text(&v["date"])[..4])
            .collect();
        let years: Vec<_> = dates.into_iter().rev().collect();
        fs::create_dir_all(format!("_site/{user}"))?;
        for year in std::iter::once("").chain(years.iter().copied()) {
            let stats = calculate(&m, &cat, year, &lists)?;
            let page = if year.is_empty() { "index" } else { year };
            let html=env.get_template("page.html")?.render(context!{user,users,year,years,name=>m["name"],avatar=>m["avatar"],checked=>m["feed_checked"],updated=>&text(&m["updated"])[..10],s=>stats,world,photos})?;
            fs::write(format!("_site/{user}/{page}.html"), html)?;
            fs::write(
                format!("_site/{user}/{page}.json"),
                serde_json::to_vec(&stats)?,
            )?;
            if year.is_empty() {
                println!(
                    "{user} {} unknown runtimes: {}",
                    stats["totals"], stats["unknown"]
                );
            }
        }
    }
    fs::write(
        "_site/index.html",
        format!(
            "<meta charset=utf-8><link rel=icon type='image/svg+xml' href='favicon.svg'><meta http-equiv=refresh content='0;url=./{0}/'><a href='./{0}/'>A Life in Film</a>",
            users[0]
        ),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn monday_streak_crosses_year_and_skips_empty_week() {
        let days = ["2023-12-31", "2024-01-01", "2024-01-02", "2024-01-15"]
            .map(|s| (s.parse().unwrap(), 1))
            .into();
        assert_eq!(streak(&days), 2);
    }
    #[test]
    fn unique_films_and_repeated_diary_entries() {
        let m = json!({"films":{"a":{"year":2001,"rating":4},"b":{"year":2001,"rating":null}},
 "diary":[{"slug":"a","date":"2024-01-02","rating":3},{"slug":"a","date":"2024-01-02","rating":4}]});
        let cat = json!({"a":{"minutes":60,"Genres":["Drama"],"Directors":["Jane"]},"b":{"minutes":60,"Directors":["Jane"]}});
        let s = calculate(&m, &cat, "", &json!({})).unwrap();
        assert_eq!(
            s["totals"],
            json!([
                [2, "Films"],
                [3, "Hours"],
                [1, "Directors"],
                [0, "Countries"],
                ["1w", "Longest Streak"],
                [1, "2+ Film Days"]
            ])
        );
        assert_eq!(s["charts"][1][0]["label"], "4.00 ★");
        assert_eq!(s["posters"][0], json!(["a"]));
        let y = calculate(&m, &cat, "2024", &json!({})).unwrap();
        assert_eq!(y["totals"][0][0], 1);
        assert_eq!(y["films"]["a"]["rating"], 3.0);
    }
}

#[test]
fn themes_and_nanogenres_are_separate() {
    let member = json!({"diary":[],"films":{"a":{"rating":4},"b":{"rating":3},"c":{"rating":5}}});
    let film =
        json!({"Themes":["Drama"],"MiniThemes":["Drama","Dark comedy"],"Nanogenres":["A, B, C"]});
    let cat = json!({"a":film,"b":film,"c":film});
    let s = calculate(&member, &cat, "", &json!({})).unwrap();
    assert_eq!(array(&s["ranked"]["Themes"][0]).len(), 2);
    assert_eq!(s["ranked"]["Themes"][0][0]["count"], 3);
    assert_eq!(s["ranked"]["Nanogenres"][1][0]["name"], "A, B, C");
    assert_eq!(s["ranked"]["Nanogenres"][1][0]["value"], "4.00");
}
