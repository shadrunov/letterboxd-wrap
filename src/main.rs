mod annual;
mod enrich;
mod feed;
mod import;
mod stats;
use anyhow::{Context, Result, ensure};
use serde_json::{Value as V, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
};

fn load(file: &str) -> Result<V> {
    Ok(serde_json::from_slice(
        &fs::read(file).context(file.to_owned())?,
    )?)
}
fn read(key: &str) -> Result<V> {
    load(&format!("data/{key}.json"))
}
fn save(key: &str, v: &V) -> Result<()> {
    let path = format!("data/{key}.json");
    fs::write(format!("{path}.tmp"), serde_json::to_vec(v)?)?;
    fs::rename(format!("{path}.tmp"), path)?;
    Ok(())
}
fn array(v: &V) -> &[V] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn text(v: &V) -> &str {
    v.as_str().unwrap_or_default()
}
fn has_snapshot(user: &str) -> Result<bool> {
    Ok(std::path::Path::new(&format!("data/{user}.json")).try_exists()?)
}

fn published_users<'a>(users: &[&'a str]) -> Result<Vec<&'a str>> {
    let mut ready = Vec::new();
    for &user in users {
        if has_snapshot(user)? {
            ready.push(user);
        } else {
            eprintln!("{user}: waiting for first full import");
        }
    }
    ensure!(
        !ready.is_empty(),
        "no complete accounts available for publication"
    );
    Ok(ready)
}

fn main() -> Result<()> {
    let config = fs::read_to_string("accounts.txt")?;
    let users: Vec<_> = config.split_whitespace().collect();
    ensure!(
        !users.is_empty()
            && users.iter().all(
                |u| u.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    && !["lists", "catalogue", "portraits", "recommendations"].contains(u)
            )
    );
    let mut args = std::env::args().skip(1);
    let cmd = args.next().unwrap_or("build".into());
    match cmd.as_str() {
        "sync" => {
            let require_refresh = match args.next().as_deref() {
                None => false,
                Some("--require-refresh") => true,
                Some(arg) => anyhow::bail!("unknown sync option {arg}"),
            };
            ensure!(args.next().is_none(), "unexpected sync arguments");
            import::sync(&users, require_refresh)?;
        }
        "members" => return import::members(&users),
        "details" => return enrich::backfill(),
        "missing" => return import::missing(&users),
        "extras" => return import::extras(&users),
        "tags" => return import::tags::refresh(&users),
        "archive" => return import::watchlist::archive(&users),
        "events" => return import::events(&users),
        "friends" => return import::features::friends(&users),
        "features" => return import::features::backfill(&users),
        "recommendations" => return import::recommendations(&users),
        "nano" => return import::nano(),
        "portraits" => return import::portraits(&users),
        "bundle" => import::bundle_photos()?,
        "build" => (),
        _ => anyhow::bail!("unknown command {cmd}"),
    }
    let users = published_users(&users)?;
    stats::build(&users)?;
    if cmd == "sync" {
        import::portraits(&users)?;
        stats::build(&users)?;
    }
    Ok(())
}
