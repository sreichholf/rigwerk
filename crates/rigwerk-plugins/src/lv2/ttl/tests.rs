use super::*;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/lv2/testdata/blank-a.ttl")
}

#[test]
fn metadata_reads_stop_at_the_file_byte_limit() {
    let path = fixture();
    let size = std::fs::metadata(&path).expect("fixture").len() as usize;
    let mut store = TtlStore::new();
    store.limits.file_bytes = size;
    store.load_file(&path).expect("exact byte limit");
    let mut store = TtlStore::new();
    store.limits.file_bytes = size - 1;
    assert!(store.load_file(&path).unwrap_err().contains("byte limit"));
}

#[test]
fn metadata_files_share_the_byte_and_file_budgets() {
    let path = fixture();
    let size = std::fs::metadata(&path).expect("fixture").len() as usize;
    let mut store = TtlStore::new();
    store.limits.bundle_bytes = size * 2;
    store.load_file(&path).expect("first file");
    store.load_file(&path).expect("exact bundle byte limit");
    assert!(store.load_file(&path).unwrap_err().contains("byte limit"));

    let mut store = TtlStore::new();
    store.limits.files = 2;
    store.load_file(&path).expect("first file");
    store.load_file(&path).expect("exact file count limit");
    assert!(store
        .load_file(&path)
        .unwrap_err()
        .contains("too many files"));
}

#[test]
fn metadata_files_share_the_triple_budget() {
    let path = fixture();
    let mut store = TtlStore::new();
    store.load_file(&path).expect("fixture");
    let count = store.triples.len();
    assert!(count > 0);
    store.limits.triples = count * 2;
    store.load_file(&path).expect("exact triple limit");
    assert!(store
        .load_file(&path)
        .unwrap_err()
        .contains("too many triples"));
}

#[test]
fn expanded_prefixes_cannot_outgrow_the_retained_text_budget() {
    let path = std::env::temp_dir().join(format!(
        "rigwerk-lv2-expanded-prefix-{}.ttl",
        std::process::id()
    ));
    let prefix = format!("http://example.test/{}/", "a".repeat(256));
    let text = format!("@prefix ex: <{prefix}> .\nex:s ex:p ex:o, ex:o .\n");
    std::fs::write(&path, &text).expect("expanded prefix fixture");
    let triple_bytes = 3 * (prefix.len() + 1);
    assert!(text.len() < triple_bytes);
    let mut store = TtlStore::new();
    store.limits.expanded_bytes = triple_bytes * 2 - 1;
    assert!(store
        .load_file(&path)
        .unwrap_err()
        .contains("expanded LV2 metadata"));
    assert_eq!(store.triples.len(), 1);
    assert_eq!(store.expanded_bytes, triple_bytes);

    let mut store = TtlStore::new();
    store.limits.expanded_bytes = triple_bytes * 4;
    store.load_file(&path).expect("first file");
    store
        .load_file(&path)
        .expect("exact aggregate expanded limit");
    assert_eq!(store.expanded_bytes, triple_bytes * 4);
    assert!(store
        .load_file(&path)
        .unwrap_err()
        .contains("expanded LV2 metadata"));
    assert_eq!(store.triples.len(), 4);
    std::fs::remove_file(path).expect("remove prefix fixture");
}

#[test]
fn expanded_text_budget_includes_literal_datatypes() {
    let path = std::env::temp_dir().join(format!(
        "rigwerk-lv2-expanded-datatype-{}.ttl",
        std::process::id()
    ));
    let prefix = format!("http://example.test/{}/", "a".repeat(256));
    std::fs::write(
        &path,
        format!("@prefix ex: <{prefix}> .\nex:s ex:p \"value\"^^ex:t .\n"),
    )
    .expect("datatype fixture");
    let triple_bytes = 3 * (prefix.len() + 1) + "value".len();
    let mut store = TtlStore::new();
    store.limits.expanded_bytes = triple_bytes - 1;
    assert!(store
        .load_file(&path)
        .unwrap_err()
        .contains("expanded LV2 metadata"));
    assert!(store.triples.is_empty());
    let mut store = TtlStore::new();
    store.limits.expanded_bytes = triple_bytes;
    store
        .load_file(&path)
        .expect("exact expanded datatype limit");
    assert_eq!(store.expanded_bytes, triple_bytes);
    assert_eq!(store.triples.len(), 1);
    std::fs::remove_file(path).expect("remove datatype fixture");
}

#[test]
fn metadata_files_share_the_deadline() {
    let mut store = TtlStore::new();
    store.load_file(&fixture()).expect("first file");
    store.expire_for_test();
    assert!(store
        .load_file(&fixture())
        .unwrap_err()
        .contains("timed out"));
}

#[test]
fn metadata_must_be_a_regular_file() {
    let mut store = TtlStore::new();
    let directory = fixture().parent().expect("fixture parent").to_path_buf();
    assert!(store
        .load_file(&directory)
        .unwrap_err()
        .contains("regular file"));
}

#[test]
fn load_metadata_construction_observes_the_shared_deadline() {
    let bundle = crate::lv2::tests::params_bundle();
    let (mut store, plugins) = crate::lv2::scan::read_bundle(&bundle).expect("metadata");
    store.expire_for_test();
    let error = crate::lv2::ports::PortTable::read_store(&store, &plugins, &plugins[0], 48_000)
        .err()
        .expect("expired metadata");
    assert!(error.contains("timed out"), "{error}");
}

#[test]
fn native_binary_selection_observes_the_shared_deadline() {
    let bundle = crate::lv2::tests::testdata("example.lv2");
    let (mut store, plugins) = crate::lv2::scan::read_bundle(&bundle).expect("metadata");
    crate::lv2::module::native_binary(&store, &plugins[0], &bundle).expect("native binary");
    store.expire_for_test();
    let error = crate::lv2::module::native_binary(&store, &plugins[0], &bundle)
        .expect_err("expired binary selection");
    assert!(error.contains("timed out"), "{error}");
}
