use super::*;

#[test]
fn a_refused_blob_reapplies_overrides_and_resets_captured_controls_now_at_default() {
    let saved = vec![PluginParamPref { id: 5, value: 0.8 }];
    let pref = PluginPref {
        params: saved.clone(),
        state: Some(PluginState::capture(
            &[1],
            &[saved[0].clone(), PluginParamPref { id: 6, value: 0.9 }],
        )),
        ..PluginPref::default()
    };
    let restore = Restore::from_pref(&pref);
    assert_eq!(restore.params(false), vec![(5, Some(0.8)), (6, None)]);
    assert_eq!(restore.params(true), vec![(6, None)]);
}
