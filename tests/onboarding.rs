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
    write("accounts.txt", "pending\nexisting\nnewuser\n");
    write(
        "data/existing.json",
        r#"{"name":"Existing","updated":"2025-01-03","films":{"film":{"year":2024}},"diary":[{"slug":"film","date":"2025-01-02"}]}"#,
    );
    write(
        "data/catalogue.json",
        r#"{"film":{"minutes":90,"Nanogenres":[]}}"#,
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
  */existing/rss/) echo '<rss><item><link>/existing/film/film/</link><watchedDate>2025-01-02</watchedDate></item></rss>' ;;
  */newuser/films/by/name/) echo '<span class="avatar"><img src="pic" alt="New user"></span><li class="griditem"><div data-item-slug="film" data-item-name="Film (2024)"><img alt="Film"></div></li>' ;;
  */newuser/diary/films/) echo '<table><tr class="diary-entry-row" data-viewing-id="1"><td class="col-rewatch icon-status-off"><a class="daydate" href="/newuser/diary/for/2025/03/04/" data-item-slug="film"></a></td></tr></table>' ;;
  */newuser/tags/films/) echo '<body class="tags" data-owner="newuser"><ul data-check-action="/ajax/tag/check/films/"><li><a href="/newuser/tag/matinée/films/">matinée</a></li><li><a href="/newuser/tag/matinée/films/">matinee</a></li></ul></body>' ;;
  */newuser/tag/matin%C3%A9e/diary/) echo '<body class="person-tagged diary" data-owner="newuser"><table><tr class="diary-entry-row" data-viewing-id="1"><td><a class="daydate" href="/newuser/tag/matinée/diary/for/2025/03/04/">4</a></td></tr><tr class="diary-entry-row" data-viewing-id="2"><td><a class="daydate" href="/newuser/tag/matinée/diary/for/2024/03/04/">4</a></td></tr></table></body>' ;;
  *) exit 22 ;;
esac
"#,
    );
    fs::set_permissions(dir.join("curl"), fs::Permissions::from_mode(0o700)).unwrap();
    for cmd in ["sync", "build", "bundle"] {
        let out = Command::new(env!("CARGO_BIN_EXE_letterboxd-wrap"))
            .current_dir(&dir)
            .env("CURL_IMPERSONATE", dir.join("curl"))
            .env("PATH", &dir)
            .arg(cmd)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let html = fs::read_to_string(dir.join("_site/existing/index.html")).unwrap();
        assert!(html.contains(">newuser</a>"));
        assert!(!html.contains(">pending</a>"));
        let annual = fs::read_to_string(dir.join("_site/newuser/2025.html")).unwrap();
        assert!(annual.contains("Most used tags"));
        assert!(annual.contains("matinée</span><span class=\"tag-count\">1</span>"));
        assert!(annual.contains("matin%C3%A9e&#x2f;diary&#x2f;for&#x2f;2025"));
        assert!(
            fs::read_to_string(dir.join("data/existing.json"))
                .unwrap()
                .contains("feed_checked")
        );
        assert!(!dir.join("data/pending.json").exists());
    }
    fs::remove_dir_all(dir).unwrap();
}
