use std::{fs, path::Path};

#[test]
fn one_function_reads_an_item_file_at_the_base() {
    let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let shared = fs::read_to_string(core.join("on_main.rs")).unwrap();
    assert!(
        shared.contains("pub fn file_at_base("),
        "missing shared base read"
    );
    for entry in fs::read_dir(&core).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) != Some("rs") || path.ends_with("on_main.rs") {
            continue;
        }
        for line in fs::read_to_string(&path).unwrap().lines() {
            assert!(
                !line.contains(".file_at(") || line.contains(".file_at(&branch, "),
                "base read outside on_main.rs: {}: {line}",
                path.display()
            );
        }
    }
    for name in ["card.rs", "lock_areas.rs"] {
        assert!(
            fs::read_to_string(core.join(name))
                .unwrap()
                .contains("file_at_base("),
            "{name}"
        );
    }
    let app = fs::read_to_string(core.join("../../shipmaster-app/src/item.rs")).unwrap();
    assert!(app.contains("file_at_base("));
    assert!(!app.contains(".file_at("));
}
