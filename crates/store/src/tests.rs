use super::*;

/// A fresh folder for one test.
fn folder(test: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("store-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("test folder");
    path
}

#[test]
fn a_save_keeps_older_versions_and_a_repeat_adds_none() {
    let home = folder("versions");
    let db = Db::at(home.join("a.db"));
    for body in ["one", "one", "two"] {
        db.write("thing", body).expect("write");
    }
    db.remove("thing").expect("remove");
    assert_eq!(db.read("thing").expect("read"), None);
    let count: i64 = Connection::open(db.path())
        .and_then(|c| c.query_row("SELECT count(*) FROM document", [], |row| row.get(0)))
        .expect("count");
    assert_eq!(count, 3, "one, two, removed");
    std::fs::remove_dir_all(home).expect("clean up");
}

#[test]
fn old_files_come_in_once_with_the_same_text_and_stay_on_disk() {
    let home = folder("import");
    let config = home.join(".config/rgb-fan-controller");
    std::fs::create_dir_all(config.join("profiles")).expect("folders");
    std::fs::write(config.join("custom_mode.json"), "{\"a\":1}").expect("write");
    std::fs::write(config.join("profiles/blue.json"), "{}").expect("write");
    std::fs::write(config.join("profiles/notes.txt"), "no").expect("write");
    let db = Db::importing(home.join("data/a.db"), home.clone());
    assert_eq!(db.read("custom_mode").expect("read").as_deref(), Some("{\"a\":1}"));
    assert_eq!(db.names("profile/").expect("names"), ["profile/blue"]);
    std::fs::write(config.join("custom_mode.json"), "changed").expect("write");
    assert_eq!(db.read("custom_mode").expect("read").as_deref(), Some("{\"a\":1}"));
    assert!(config.join("profiles/blue.json").exists());
    std::fs::remove_dir_all(home).expect("clean up");
}
