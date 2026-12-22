//! Item 124: the golden directory is the complete set of named v1 documents.
use serde_json::Value;
use std::{fs, path::Path};

#[test]
fn the_golden_files_are_the_shipmaster_documents_named_for_their_schema() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/json-v1");
    let mut names: Vec<_> = fs::read_dir(&root)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "README.md",
            "shipmaster-answer.json",
            "shipmaster-error.json",
            "shipmaster-item-check.json",
            "shipmaster-item-new.json",
            "shipmaster-item-ready.json",
            "shipmaster-pending.json",
            "shipmaster-report.json",
            "shipmaster-status.json",
            "shipmaster-watch-dead.json",
            "shipmaster-watch-finished.json",
            "shipmaster-watch-live.json",
            "shipmaster-watch-no-run.json",
            "shipmaster-watch-paged.json",
        ]
    );
    for name in names.iter().filter(|name| name.ends_with(".json")) {
        let document: Value =
            serde_json::from_str(&fs::read_to_string(root.join(name)).unwrap()).unwrap();
        let schema = if name.starts_with("shipmaster-watch-") {
            "shipmaster-watch"
        } else {
            name.strip_suffix(".json").unwrap()
        };
        assert_eq!(document["schema"], schema, "{name}");
        assert_eq!(document["version"], 1, "{name}");
    }
}
