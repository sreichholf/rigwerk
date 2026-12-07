use super::*;

#[test]
fn one_candidate_and_its_port_scan_observe_the_metadata_deadline() {
    let bundle = crate::lv2::tests::params_bundle();
    let (mut store, plugins) = read_bundle(&bundle).expect("metadata");
    store.expire_for_test();
    assert!(read_ports(&store, &plugins[0])
        .err()
        .expect("expired port scan")
        .contains("timed out"));
    assert!(candidate(
        &bundle,
        &store,
        &plugins,
        &plugins[0],
        &mut CandidateBudget::default()
    )
    .expect_err("expired candidate")
    .contains("timed out"));
}

#[test]
fn candidates_share_text_and_row_budgets_including_referenced_vendor_names() {
    let bundle =
        std::env::temp_dir().join(format!("rigwerk-lv2-row-budget-{}.lv2", std::process::id()));
    std::fs::create_dir_all(&bundle).expect("bundle");
    let binary = format!("plugin.{PLATFORM_BINARY_EXTENSION}");
    std::fs::write(bundle.join(&binary), b"").expect("binary");
    std::fs::write(bundle.join("manifest.ttl"), format!(r#"
@prefix lv2: <http://lv2plug.in/ns/lv2core#> .
@prefix doap: <http://usefulinc.com/ns/doap#> .
<urn:a> a lv2:Plugin ; lv2:binary <{binary}> ; doap:maintainer <urn:vendor> ; lv2:port <urn:in>, <urn:out> .
<urn:b> a lv2:Plugin ; lv2:binary <{binary}> ; doap:maintainer <urn:vendor> ; lv2:port <urn:in>, <urn:out> .
<urn:in> a lv2:AudioPort, lv2:InputPort ; lv2:index 0 ; lv2:symbol "in" .
<urn:out> a lv2:AudioPort, lv2:OutputPort ; lv2:index 1 ; lv2:symbol "out" .
<urn:vendor> <http://xmlns.com/foaf/0.1/name> "shared vendor label" .
"#)).expect("manifest");
    let (store, plugins) = read_bundle(&bundle).expect("metadata");
    let first = candidate(
        &bundle,
        &store,
        &plugins,
        &plugins[0],
        &mut CandidateBudget::default(),
    )
    .expect("candidate")
    .expect("audio effect");
    assert_eq!(first.vendor, "shared vendor label");
    let bytes = first.path.as_os_str().as_encoded_bytes().len()
        + first.plugin_uri.len()
        + first.name.len()
        + first.vendor.len()
        + first.category.len();
    let mut budget = CandidateBudget {
        rows: 2,
        bytes: bytes * 2,
    };
    for plugin in &plugins {
        candidate(&bundle, &store, &plugins, plugin, &mut budget).expect("exact aggregate limit");
    }
    assert_eq!((budget.rows, budget.bytes), (0, 0));

    let mut budget = CandidateBudget {
        rows: 2,
        bytes: bytes * 2 - 1,
    };
    candidate(&bundle, &store, &plugins, &plugins[0], &mut budget).expect("first row");
    assert!(
        candidate(&bundle, &store, &plugins, &plugins[1], &mut budget)
            .unwrap_err()
            .contains("string byte limit")
    );

    let mut budget = CandidateBudget {
        rows: 1,
        bytes: bytes * 2,
    };
    candidate(&bundle, &store, &plugins, &plugins[0], &mut budget).expect("first row");
    assert!(
        candidate(&bundle, &store, &plugins, &plugins[1], &mut budget)
            .unwrap_err()
            .contains("candidate count limit")
    );
    std::fs::remove_dir_all(&bundle).expect("remove fixture");
}
