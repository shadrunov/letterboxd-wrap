#![cfg(unix)]
use std::{fs, os::unix::fs::PermissionsExt, process::Command};

#[test]
fn login_only_needs_an_accounts_entry() {
    let dir = std::env::temp_dir().join(format!(
        "wrap-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    fs::create_dir(dir.join("data")).unwrap();
    fs::create_dir(dir.join("static")).unwrap();
    let write = |path: &str, content: &str| fs::write(dir.join(path), content).unwrap();
    write("accounts.txt", "pending\nexisting\nstale\nnewuser\n");
    write(
        "data/existing.json",
        r#"{"name":"Existing","updated":"2025-01-03","films":{"film":{"year":2024}},"diary":[{"slug":"film","date":"2025-01-02"}]}"#,
    );
    write(
        "data/stale.json",
        r#"{"name":"Stale","updated":"2025-01-03","films":{"film":{"year":2024}},"diary":[{"slug":"film","date":"2025-01-02"}]}"#,
    );
    write(
        "data/catalogue.json",
        r#"{"film":{"minutes":90,"Nanogenres":[]},"new-film":{"minutes":100,"Nanogenres":[]}}"#,
    );
    write("data/portraits.json", "{}");
    write("data/lists.json", "{}");
    write("lists.json", "[]");
    write("world.json", "{}");
    write(
        "curl",
        r#"#!/bin/sh
for url do :; done
case "$url" in
  */pending/films/by/name/) printf '%s\n' "$url" >> challenged
    printf '\ncloudflare: challenge 403\n' >&2
    exit 22 ;;
  */existing/rss/) echo '<rss><item><link>/existing/film/film/</link><watchedDate>2025-01-02</watchedDate></item></rss>' ;;
  */existing/lists/) echo '<article class="list-summary"><h2 class="name"><a href="/existing/list/top-films/">My Top Films</a></h2></article>' ;;
  */existing/list/top-films/) echo '<meta name="description" content="A list of 1 film compiled on Letterboxd"><time datetime="2026-01-01"></time><a href="/existing/tag/top2025/lists/">top2025</a><div data-backdrop="banner"></div><li class="posteritem"><div data-item-slug="film"></div></li>' ;;
  */stale/rss/) echo '<rss><item><link>/stale/film/new-film/</link><watchedDate>2025-01-09</watchedDate></item></rss>' ;;
  */stale/diary/films/) echo '<table><tr class="diary-entry-row" data-viewing-id="2"><td class="col-production"><h2>New Film</h2><i data-item-slug="new-film"></i></td><td class="col-releaseyear">2023</td><td class="col-rewatch icon-status-off"><a class="daydate" href="/stale/diary/for/2025/01/09/">9</a></td></tr><tr class="diary-entry-row" data-viewing-id="1"><td class="col-rewatch icon-status-off"><a class="daydate" href="/stale/diary/for/2025/01/02/" data-item-slug="film">2</a></td></tr></table>' ;;
  */newuser/films/by/name/) echo '<span class="avatar"><img src="pic" alt="New user"></span><li class="griditem"><div data-item-slug="film" data-item-name="Film (2024)"><img alt="Film"></div></li>' ;;
  */newuser/diary/films/) if [ ! -f retried-diary ]; then
    : > retried-diary
    printf '\ncloudflare: challenge 200\n' >&2
    echo '<title>Just a moment...</title>'
  else
    echo '<table><tr class="diary-entry-row" data-viewing-id="1"><td class="col-rewatch icon-status-off"><a class="daydate" href="/newuser/diary/for/2025/03/04/" data-item-slug="film"></a></td></tr></table>'
  fi ;;
  */newuser/tags/films/) echo '<body class="tags" data-owner="newuser"><ul data-check-action="/ajax/tag/check/films/"><li><a href="/newuser/tag/matinée/films/">matinée</a></li><li><a href="/newuser/tag/matinée/films/">matinee</a></li></ul></body>' ;;
  */newuser/tag/matin%C3%A9e/diary/) echo '<body class="person-tagged diary" data-owner="newuser"><table><tr class="diary-entry-row" data-viewing-id="1"><td><a class="daydate" href="/newuser/tag/matinée/diary/for/2025/03/04/">4</a></td></tr><tr class="diary-entry-row" data-viewing-id="2"><td><a class="daydate" href="/newuser/tag/matinée/diary/for/2024/03/04/">4</a></td></tr></table></body>' ;;
  *) exit 22 ;;
esac
"#,
    );
    fs::set_permissions(dir.join("curl"), fs::Permissions::from_mode(0o700)).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_letterboxd-wrap"))
            .current_dir(&dir)
            .env("CURL_IMPERSONATE", dir.join("curl"))
            .env("PATH", &dir)
            .args(args)
            .output()
            .unwrap()
    };
    let out = run(&["sync", "--require-refresh"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(
        stderr.contains("pending: first full import failed"),
        "{stderr}"
    );
    assert!(
        stderr.contains("Cloudflare challenge (HTTP 403)"),
        "{stderr}"
    );
    assert_eq!(
        fs::read_to_string(dir.join("challenged"))
            .unwrap()
            .lines()
            .count(),
        2
    );
    assert!(!dir.join("_site").exists());

    write("accounts.txt", "existing\nstale\nnewuser\n");
    let sync = &["sync", "--require-refresh"][..];
    for args in [sync, &["build"], &["bundle"]] {
        let out = run(args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let html = fs::read_to_string(dir.join("_site/existing/index.html")).unwrap();
        assert!(html.contains(">newuser</a>"));
        assert!(!html.contains(">pending</a>"));
        let existing_annual = fs::read_to_string(dir.join("_site/existing/2025.html")).unwrap();
        assert!(existing_annual.contains(">My Top Films</a>"));
        let annual = fs::read_to_string(dir.join("_site/newuser/2025.html")).unwrap();
        assert!(annual.contains("Most used tags"));
        assert!(annual.contains("matinée</span><span class=\"tag-count\">1</span>"));
        assert!(annual.contains("matin%C3%A9e&#x2f;diary&#x2f;for&#x2f;2025"));
        let recovered = fs::read_to_string(dir.join("data/stale.json")).unwrap();
        assert!(recovered.contains("2025-01-09"));
        assert!(recovered.contains("2025-01-02"));
        assert!(recovered.contains("New Film"));
        assert!(
            fs::read_to_string(dir.join("data/existing.json"))
                .unwrap()
                .contains("feed_checked")
        );
        assert!(!dir.join("data/pending.json").exists());
    }
    write("accounts.txt", "pending\nexisting\nstale\nnewuser\n");
    assert!(run(&["build"]).status.success());
    let html = fs::read_to_string(dir.join("_site/existing/index.html")).unwrap();
    assert!(!html.contains(">pending</a>"));
    fs::remove_dir_all(dir).unwrap();
}
