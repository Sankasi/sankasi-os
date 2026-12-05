//! The Store and hourly checker can publish concurrently without sharing a temp name.
#[test]
fn bl525_concurrent_status_writers_publish_complete_json_without_rename_failures() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("updates.json");
    sankasi_updates::write_status(&path, r#"{"total":0}"#).unwrap();
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(8));
    let workers: Vec<_> = (0..8).map(|writer| {
        let path = path.clone();
        let barrier = barrier.clone();
        std::thread::spawn(move || {
            barrier.wait();
            for iteration in 0..32 {
                sankasi_updates::write_status(&path, &format!(r#"{{"total":{writer},"iteration":{iteration},"packages":["complete"]}}"#)).unwrap();
                let value: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
                assert!(value["total"].as_u64().is_some());
            }
        })
    }).collect();
    for worker in workers {
        worker.join().unwrap();
    }
}
