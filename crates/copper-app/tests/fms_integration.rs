use copper_app::features::fms::{fms_ingest, fms_index_rebuild_at};
use std::fs;
use tempfile::TempDir;

#[tokio::test]
async fn ingest_accepts_then_rejects_duplicate_and_rebuilds_index() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("fms");
    fs::create_dir_all(&root).unwrap();
    let source = tmp.path().join("sample.txt");
    fs::write(&source, "FMS integration test\n").unwrap();

    let first = fms_ingest(&root, source.to_str().unwrap(), None, "integration").await.unwrap();
    assert_eq!(first, "accepted");
    let second = fms_ingest(&root, source.to_str().unwrap(), Some("chat-12"), "integration").await.unwrap();
    assert_eq!(second, "rejected_duplicate");

    let sha = copper_app::features::fms::hash_for_path(&source).await.unwrap();
    let hash_dir = root.join(&sha);
    assert!(hash_dir.join("seal.json").exists());
    assert!(!root.join(format!(".{sha}.lock")).exists());
    let activity = fs::read_to_string(hash_dir.join("activity.jsonl")).unwrap();
    let lines: Vec<_> = activity.lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].contains("accepted"));
    assert!(lines[1].contains("rejected_duplicate"));
    assert!(lines[1].contains("chat-12"));
    assert_eq!(fms_index_rebuild_at(&root).await.unwrap().len(), 1);
}
