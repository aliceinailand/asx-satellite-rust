use copper_app::features::fms::{
    fms_ingest, fms_index_rebuild_at, open_payload_at, PAYLOAD_BIN,
};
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
    let payload = hash_dir.join(PAYLOAD_BIN);
    assert!(payload.exists(), "MISS must copy payload.bin");
    assert_eq!(fs::read(&payload).unwrap(), b"FMS integration test\n");
    fs::remove_file(&source).unwrap();
    let opened = open_payload_at(&root, &sha).unwrap();
    assert_eq!(opened, payload);
    assert_eq!(fs::read(&opened).unwrap(), b"FMS integration test\n");
    let activity = fs::read_to_string(hash_dir.join("activity.jsonl")).unwrap();
    let lines: Vec<_> = activity.lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].contains("accepted"));
    assert!(lines[1].contains("rejected_duplicate"));
    assert!(lines[1].contains("chat-12"));
    assert!(lines[1].contains(&sha));
    assert_eq!(fms_index_rebuild_at(&root).await.unwrap().len(), 1);
}
