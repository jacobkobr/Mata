use super::*;
#[test]
#[ignore = "release measurement"]
fn search_10000() -> Result<()> {
    let path = format!("target/bench-{}.sqlite", std::process::id());
    let db = Db::open(&path)?;
    db.sql("BEGIN;WITH RECURSIVE ids(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM ids WHERE i<1000) INSERT INTO threads(mode,title) SELECT 0,'Discussion '||i FROM ids;
 WITH RECURSIVE ids(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM ids WHERE i<5000) INSERT INTO turns(thread,prompt,answer,model,state) SELECT ((i-1)%1000)+1,'Question '||i,CASE WHEN i%101=0 THEN 'cobalt blue' ELSE 'A sentence about pigments' END,'fixture','Complete' FROM ids;COMMIT;")?;
    let mut times = vec![];
    for _ in 0..101 {
        let start = std::time::Instant::now();
        assert_eq!(db.history(0, "cobalt")?.len(), 49);
        times.push(start.elapsed());
    }
    times.sort();
    println!(
        "Search over 10,000 messages, n=101, median {:?}, p95 {:?}",
        times[50], times[95]
    );
    drop(db);
    std::fs::remove_file(path).unwrap();
    Ok(())
}
