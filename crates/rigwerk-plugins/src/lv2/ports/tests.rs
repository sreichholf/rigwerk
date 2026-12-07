use super::*;

fn metadata(name: &str, body: &str) -> TtlStore {
    let path = std::env::temp_dir().join(format!(
        "rigwerk-lv2-ports-{name}-{}.ttl",
        std::process::id()
    ));
    std::fs::write(&path, body).expect("metadata fixture");
    let mut store = TtlStore::new();
    store.load_file(&path).expect("parse fixture");
    std::fs::remove_file(path).expect("remove fixture");
    store
}

#[test]
fn repeated_scale_point_relations_do_not_duplicate_retained_labels() {
    let store = metadata("repeated-point", &format!(
        "<urn:port> <{LV2_SCALE_POINT}> <urn:point>, <urn:point> .\n<urn:point> <{RDF_VALUE}> 1 ; <{RDFS_LABEL}> \"label\" ."
    ));
    let points = read_points(
        &store,
        "urn:port",
        1.0,
        &mut ParameterBudget {
            points: 1,
            bytes: 5,
        },
    )
    .expect("scale points");
    assert_eq!(points.len(), 1);
    assert_eq!(points[0].label, "label");
}

#[test]
fn scale_point_metadata_observes_the_shared_deadline() {
    let (mut store, plugins) = read_bundle(&crate::lv2::tests::params_bundle()).expect("metadata");
    let node = store
        .iris(&plugins[0], LV2_PORT)
        .into_iter()
        .find(|node| !store.iris(node, LV2_SCALE_POINT).is_empty())
        .expect("scale points");
    assert!(
        !read_points(&store, &node, 1.0, &mut ParameterBudget::default())
            .expect("scale points")
            .is_empty()
    );
    store.expire_for_test();
    assert!(
        read_points(&store, &node, 1.0, &mut ParameterBudget::default())
            .unwrap_err()
            .contains("timed out")
    );
}

#[test]
fn control_ranges_share_the_retained_string_and_point_budgets() {
    let store = metadata("shared-points", &format!(
        "<urn:a> <{LV2_SCALE_POINT}> <urn:point> .\n<urn:b> <{LV2_SCALE_POINT}> <urn:point> .\n<urn:point> <{RDF_VALUE}> 1 ; <{RDFS_LABEL}> \"sixsix\" ."
    ));
    let mut budget = ParameterBudget {
        points: 2,
        bytes: 11,
    };
    let first = read_range(&store, "urn:a", 0, false, 48_000, &mut budget).expect("first range");
    assert_eq!(first.points[0].label, "sixsix");
    assert!(read_range(&store, "urn:b", 1, false, 48_000, &mut budget)
        .expect_err("aggregate bytes")
        .contains("string byte limit"));
    assert_eq!(budget.bytes, 5);

    let mut budget = ParameterBudget {
        points: 1,
        bytes: 12,
    };
    read_range(&store, "urn:a", 0, false, 48_000, &mut budget).expect("first point");
    assert!(read_range(&store, "urn:b", 1, false, 48_000, &mut budget)
        .expect_err("aggregate point count")
        .contains("too many scale points"));

    let mut budget = ParameterBudget {
        points: 2,
        bytes: 12,
    };
    read_range(&store, "urn:a", 0, false, 48_000, &mut budget).expect("first range");
    read_range(&store, "urn:b", 1, false, 48_000, &mut budget).expect("exact aggregate limit");
    assert_eq!((budget.points, budget.bytes), (0, 0));
}

#[test]
fn shared_unit_symbols_consume_the_table_string_budget() {
    let store = metadata("shared-units", &format!(
        "<urn:a> <{UNITS_UNIT}> <urn:unit> .\n<urn:b> <{UNITS_UNIT}> <urn:unit> .\n<urn:unit> <{UNITS_SYMBOL}> \"units\" ."
    ));
    let mut budget = ParameterBudget {
        points: 0,
        bytes: 5,
    };
    let first = read_range(&store, "urn:a", 0, false, 48_000, &mut budget).expect("first range");
    assert_eq!(first.unit, "units");
    assert!(read_range(&store, "urn:b", 1, false, 48_000, &mut budget)
        .expect_err("shared unit expansion")
        .contains("string byte limit"));
}

#[test]
fn repeated_port_relations_are_read_once_in_first_seen_order() {
    let store = metadata(
        "repeated-ports",
        &format!("<urn:plugin> <{LV2_PORT}> <urn:b>, <urn:a>, <urn:b> ."),
    );
    assert_eq!(
        port_nodes(&store, "urn:plugin").expect("ports"),
        ["urn:b", "urn:a"]
    );
}
