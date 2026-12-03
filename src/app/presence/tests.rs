use super::StagePresence;
use crate::app::chain::ChainStage;
use rigwerk_audio::PathMix;

#[test]
fn every_stage_is_shown_by_default() {
    let shown = StagePresence::default();
    assert!(shown.all_shown());
    for stage in [
        ChainStage::Double,
        ChainStage::Pitch,
        ChainStage::Comp,
        ChainStage::PreEq,
        ChainStage::Gate,
        ChainStage::Cab,
        ChainStage::PostEq,
        ChainStage::Nam(0),
        ChainStage::Effect(0),
    ] {
        assert!(shown.shows(stage), "{stage:?} is shown");
    }
}

#[test]
fn presence_covers_the_builtins_only() {
    let mut shown = StagePresence::default();
    assert!(shown.set(ChainStage::Gate, false));
    assert!(!shown.set(ChainStage::Gate, false), "already hidden");
    assert!(!shown.set(ChainStage::Nam(0), false));
    assert!(!shown.set(ChainStage::Effect(0), false));
    assert!(!shown.shows(ChainStage::Gate));
    assert!(shown.shows(ChainStage::Nam(0)) && shown.shows(ChainStage::Effect(0)));
    assert!(!shown.all_shown());
}

#[test]
fn hiding_clears_only_the_hidden_stages() {
    let shown = StagePresence {
        pre_eq: false,
        cab: false,
        ..StagePresence::default()
    };
    let mut mix = PathMix::default();
    mix.eqs[0].enabled = true;
    mix.cab.enabled = true;
    shown.disable_hidden(&mut mix);
    assert!(!mix.eqs[0].enabled, "the hidden pre EQ is off");
    assert!(!mix.cab.enabled, "the hidden cab is off");
    assert!(mix.eqs[1].enabled, "the shown post EQ keeps its flag");
}
