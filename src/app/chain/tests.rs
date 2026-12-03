use super::ChainSelection;
use crate::app::presence::StagePresence;
use rigwerk_audio::EqSlot;

#[test]
fn eq_edit_round_trips_through_selection() {
    assert_eq!(
        ChainSelection::from_eq_edit(EqSlot::Pre).eq_slot(),
        Some(EqSlot::Pre)
    );
    assert_eq!(
        ChainSelection::from_eq_edit(EqSlot::Post).eq_slot(),
        Some(EqSlot::Post)
    );
}

#[test]
fn plugin_selection_clamps_after_remove() {
    assert_eq!(
        ChainSelection::Plugin(3).clamp(2),
        ChainSelection::Plugin(1)
    );
    assert_eq!(ChainSelection::Plugin(0).clamp(0), ChainSelection::Plugins);
}

#[test]
fn selection_follows_its_effect_after_remove() {
    // Removing an earlier effect keeps the same effect selected.
    assert_eq!(
        ChainSelection::Plugin(2).after_removal(0, 2),
        ChainSelection::Plugin(1)
    );
    // Removing a later one leaves the selection alone.
    assert_eq!(
        ChainSelection::Plugin(0).after_removal(1, 2),
        ChainSelection::Plugin(0)
    );
    // Removing the selected last effect selects the new last one.
    assert_eq!(
        ChainSelection::Plugin(2).after_removal(2, 2),
        ChainSelection::Plugin(1)
    );
    assert_eq!(
        ChainSelection::Plugin(0).after_removal(0, 0),
        ChainSelection::Plugins
    );
    assert_eq!(
        ChainSelection::Gate.after_removal(0, 0),
        ChainSelection::Gate
    );
    // Removing the selected effect selects the one that slid into place.
    assert_eq!(
        ChainSelection::Plugin(1).after_removal(1, 2),
        ChainSelection::Plugin(1)
    );
    assert_eq!(
        ChainSelection::Plugins.after_removal(0, 1),
        ChainSelection::Plugins
    );
}

#[test]
fn output_device_selection_falls_back_to_the_master() {
    assert_eq!(
        ChainSelection::OutputDevice(0).clamp_output(1),
        ChainSelection::OutputDevice(0)
    );
    assert_eq!(
        ChainSelection::OutputDevice(1).clamp_output(1),
        ChainSelection::Output
    );
    assert_eq!(ChainSelection::Gate.clamp_output(0), ChainSelection::Gate);
    // The effect clamp leaves output devices alone.
    assert_eq!(
        ChainSelection::OutputDevice(0).clamp(0),
        ChainSelection::OutputDevice(0)
    );
    assert_eq!(ChainSelection::OutputDevice(0).eq_slot(), None);
}

/// A stack with one block in `position`, for the chain-order tests.
fn one_block(position: rigwerk_audio::NamPosition) -> rigwerk_audio::NamStack {
    use rigwerk_audio::{NamBlockControls, NamStack};
    let mut stack = NamStack::default();
    stack.push(NamBlockControls {
        id: 0,
        position,
        ..NamBlockControls::default()
    });
    stack
}

fn path_mix(
    gate: rigwerk_audio::StagePlacement,
    compressor: rigwerk_audio::StagePlacement,
    is_return: bool,
) -> rigwerk_audio::PathMix {
    let mut mix = rigwerk_audio::PathMix::default();
    mix.gate.slot = gate;
    mix.compressor.slot = compressor;
    if is_return {
        mix.feed = rigwerk_audio::PathFeed::Sends;
    }
    mix
}

#[test]
fn the_chain_is_in_signal_order_with_the_gate_where_its_slot_says() {
    use super::{chain_stages, ChainStage::*};
    use rigwerk_audio::StagePlacement;
    let pre = one_block(rigwerk_audio::NamPosition::Pre);
    assert_eq!(
        chain_stages(
            2,
            StagePlacement::Output,
            StagePlacement::Input,
            &pre,
            false,
            &StagePresence::default()
        ),
        [
            Double,
            Pitch,
            Comp,
            PreEq,
            Nam(0),
            Effect(0),
            Effect(1),
            Cab,
            Gate,
            PostEq
        ]
    );
    assert_eq!(
        chain_stages(
            2,
            StagePlacement::BeforeEffects,
            StagePlacement::Input,
            &pre,
            false,
            &StagePresence::default()
        ),
        [
            Double,
            Pitch,
            Comp,
            PreEq,
            Gate,
            Nam(0),
            Effect(0),
            Effect(1),
            Cab,
            PostEq
        ]
    );
    assert_eq!(
        chain_stages(
            0,
            StagePlacement::Output,
            StagePlacement::Input,
            &pre,
            false,
            &StagePresence::default()
        ),
        [Double, Pitch, Comp, PreEq, Nam(0), Cab, Gate, PostEq]
    );
}

#[test]
fn hidden_stages_leave_the_chain_in_order() {
    use super::{chain_stages, ChainStage::*};
    use rigwerk_audio::StagePlacement;
    let nam = one_block(rigwerk_audio::NamPosition::Pre);
    let hidden_pre = StagePresence {
        pre_eq: false,
        ..StagePresence::default()
    };
    let collapsed = chain_stages(
        0,
        StagePlacement::BeforeEffects,
        StagePlacement::Input,
        &nam,
        false,
        &hidden_pre,
    );
    assert_eq!(collapsed, [Double, Pitch, Comp, Gate, Nam(0), Cab, PostEq]);
    let comp = collapsed.iter().position(|stage| *stage == Comp).unwrap();
    let gate = collapsed.iter().position(|stage| *stage == Gate).unwrap();
    assert_eq!(comp + 1, gate, "the gate follows the compressor");

    let hidden = StagePresence {
        double: false,
        pitch: false,
        gate: false,
        cab: false,
        post_eq: false,
        ..StagePresence::default()
    };
    assert_eq!(
        chain_stages(
            1,
            StagePlacement::Output,
            StagePlacement::Input,
            &nam,
            false,
            &hidden,
        ),
        [Comp, PreEq, Nam(0), Effect(0)]
    );
}

#[test]
fn a_hidden_neighbour_is_skipped() {
    use super::{neighbour_stage, ChainStage::*};
    use rigwerk_audio::StagePlacement;
    let nam = one_block(rigwerk_audio::NamPosition::Pre);
    let hidden = StagePresence {
        pre_eq: false,
        gate: false,
        ..StagePresence::default()
    };
    let stepped = |stage, forward| {
        neighbour_stage(
            stage,
            0,
            &path_mix(StagePlacement::BeforeEffects, StagePlacement::Input, false),
            &nam,
            &hidden,
            forward,
        )
    };
    assert_eq!(stepped(Comp, true), Some(Nam(0)));
    assert_eq!(stepped(Nam(0), false), Some(Comp));
    assert_eq!(stepped(PreEq, true), None, "a hidden stage has no place");
}

#[test]
fn the_nam_block_sits_before_effects_by_default_and_after_when_post() {
    use super::{chain_stages, ChainStage::*};
    use rigwerk_audio::{NamPosition, StagePlacement};
    assert_eq!(NamPosition::default(), NamPosition::Pre);
    let pre = one_block(NamPosition::Pre);
    let post = one_block(NamPosition::Post);
    assert_eq!(
        chain_stages(
            1,
            StagePlacement::Output,
            StagePlacement::Input,
            &pre,
            false,
            &StagePresence::default()
        ),
        [
            Double,
            Pitch,
            Comp,
            PreEq,
            Nam(0),
            Effect(0),
            Cab,
            Gate,
            PostEq
        ]
    );
    assert_eq!(
        chain_stages(
            1,
            StagePlacement::Output,
            StagePlacement::Input,
            &post,
            false,
            &StagePresence::default()
        ),
        [
            Double,
            Pitch,
            Comp,
            PreEq,
            Effect(0),
            Nam(0),
            Cab,
            Gate,
            PostEq
        ]
    );
    assert_eq!(
        chain_stages(
            1,
            StagePlacement::BeforeEffects,
            StagePlacement::Input,
            &post,
            false,
            &StagePresence::default()
        ),
        [
            Double,
            Pitch,
            Comp,
            PreEq,
            Gate,
            Effect(0),
            Nam(0),
            Cab,
            PostEq
        ]
    );
    let stages = chain_stages(
        1,
        StagePlacement::Output,
        StagePlacement::Input,
        &post,
        false,
        &StagePresence::default(),
    );
    let nam = stages
        .iter()
        .position(|stage| *stage == Nam(0))
        .expect("nam");
    let cab = stages.iter().position(|stage| *stage == Cab).expect("cab");
    let gate = stages
        .iter()
        .position(|stage| *stage == Gate)
        .expect("gate");
    assert_eq!(nam + 1, cab, "the cabinet follows a post NAM block");
    assert_eq!(cab + 1, gate, "the cabinet precedes a post gate");
}

#[test]
fn nam_blocks_in_both_positions_appear_in_signal_order() {
    use super::{chain_stages, neighbour_stage, ChainStage::*};
    use rigwerk_audio::{NamBlockControls, NamPosition, NamStack, StagePlacement};
    let mut stack = NamStack::default();
    for (id, position) in [
        (0, NamPosition::Pre),
        (1, NamPosition::Pre),
        (2, NamPosition::Post),
    ] {
        assert!(stack.push(NamBlockControls {
            id,
            position,
            ..NamBlockControls::default()
        }));
    }
    assert_eq!(
        chain_stages(
            2,
            StagePlacement::Output,
            StagePlacement::Input,
            &stack,
            false,
            &StagePresence::default()
        ),
        [
            Double,
            Pitch,
            Comp,
            PreEq,
            Nam(0),
            Nam(1),
            Effect(0),
            Effect(1),
            Nam(2),
            Cab,
            Gate,
            PostEq
        ]
    );
    // An empty stack still gets one row: the sheet's way in.
    assert_eq!(
        chain_stages(
            0,
            StagePlacement::Output,
            StagePlacement::Input,
            &NamStack::default(),
            false,
            &StagePresence::default()
        ),
        [Double, Pitch, Comp, PreEq, Nam(0), Cab, Gate, PostEq]
    );
    // ‹ › walks from the Pre group into the effects and into the Post group.
    assert_eq!(
        neighbour_stage(
            Nam(1),
            2,
            &path_mix(StagePlacement::Output, StagePlacement::Input, false),
            &stack,
            &StagePresence::default(),
            true
        ),
        Some(Effect(0))
    );
    assert_eq!(
        neighbour_stage(
            Nam(2),
            2,
            &path_mix(StagePlacement::Output, StagePlacement::Input, false),
            &stack,
            &StagePresence::default(),
            false
        ),
        Some(Effect(1))
    );
}

#[test]
fn neighbours_walk_the_chain_and_stop_at_its_ends() {
    use super::{neighbour_stage, ChainStage::*};
    use rigwerk_audio::StagePlacement;
    let nam = one_block(rigwerk_audio::NamPosition::Pre);
    let next = |stage, gate| {
        neighbour_stage(
            stage,
            1,
            &path_mix(gate, StagePlacement::Input, false),
            &nam,
            &StagePresence::default(),
            true,
        )
    };
    let previous = |stage, gate| {
        neighbour_stage(
            stage,
            1,
            &path_mix(gate, StagePlacement::Input, false),
            &nam,
            &StagePresence::default(),
            false,
        )
    };
    assert_eq!(next(Comp, StagePlacement::BeforeEffects), Some(PreEq));
    assert_eq!(next(PreEq, StagePlacement::BeforeEffects), Some(Gate));
    assert_eq!(next(Gate, StagePlacement::BeforeEffects), Some(Nam(0)));
    assert_eq!(next(Nam(0), StagePlacement::BeforeEffects), Some(Effect(0)));
    assert_eq!(next(Effect(0), StagePlacement::BeforeEffects), Some(Cab));
    assert_eq!(next(Cab, StagePlacement::BeforeEffects), Some(PostEq));
    assert_eq!(next(Effect(0), StagePlacement::Output), Some(Cab));
    assert_eq!(next(Cab, StagePlacement::Output), Some(Gate));
    assert_eq!(next(Gate, StagePlacement::Output), Some(PostEq));
    assert_eq!(previous(PostEq, StagePlacement::Output), Some(Gate));
    assert_eq!(previous(Gate, StagePlacement::Output), Some(Cab));
    assert_eq!(next(PostEq, StagePlacement::Output), None);
    assert_eq!(previous(PreEq, StagePlacement::Output), Some(Comp));
    assert_eq!(next(Pitch, StagePlacement::Output), Some(Comp));
    assert_eq!(previous(Pitch, StagePlacement::Output), Some(Double));
    assert_eq!(next(Double, StagePlacement::Output), Some(Pitch));
    assert_eq!(
        previous(Double, StagePlacement::Output),
        None,
        "the double is first"
    );
    assert_eq!(
        next(Effect(4), StagePlacement::Output),
        None,
        "not in the chain"
    );
}

#[test]
fn stages_switch_on_and_off_per_path() {
    use super::ChainStage;
    // Switching an effect publishes a view set, which only the UI thread does.
    let _main = rigwerk_audio::claim_main_thread();
    let mut app = crate::app::blank_app();
    assert!(app.stage_on(0, ChainStage::PreEq));
    app.set_stage_on(0, ChainStage::PreEq, false);
    assert!(!app.paths[0].as_ref().unwrap().mix.eqs[0].enabled);
    assert!(app.paths[0].as_ref().unwrap().mix.eqs[1].enabled);
    app.set_stage_on(0, ChainStage::Gate, true);
    assert!(app.stage_on(0, ChainStage::Gate));
    app.engine.restore_plugins(
        0,
        vec![rigwerk_audio::PluginPref {
            name: "A".to_owned(),
            path: "a.vst3".to_owned(),
            ..Default::default()
        }],
    );
    app.set_stage_on(0, ChainStage::Effect(0), false);
    assert!(app.engine.plugin_views(0)[0].bypass);
    assert!(!app.stage_on(0, ChainStage::Effect(0)));
    assert!(!app.stage_on(3, ChainStage::PreEq), "no path in slot 3");
}

#[test]
fn the_pitch_stage_switches_on_and_off_and_keeps_its_settings() {
    use super::ChainStage;
    use rigwerk_audio::PitchSettings;
    let mut app = crate::app::blank_app();
    assert!(!app.stage_on(0, ChainStage::Pitch), "off by default");
    app.set_path_pitch(PitchSettings {
        bypass: true,
        semitones: -2,
        ..PitchSettings::default()
    });
    app.set_stage_on(0, ChainStage::Pitch, true);
    assert!(app.stage_on(0, ChainStage::Pitch));
    let pitch = app.path().mix.pitch;
    assert!(pitch.enabled);
    assert!(pitch.bypass, "on/off is not the bypass");
    assert_eq!(pitch.semitones, -2);
    assert_eq!(app.engine.shared.path(0).mix().pitch, pitch, "pushed");
    app.set_stage_on(0, ChainStage::Pitch, false);
    assert!(!app.stage_on(0, ChainStage::Pitch));
    assert_eq!(app.path().mix.pitch.semitones, -2);
}

#[test]
fn the_pitch_stage_is_first_and_not_on_a_return() {
    use super::{chain_stages, neighbour_stage, ChainStage::*};
    use rigwerk_audio::{NamPosition, StagePlacement};
    let nam = one_block(NamPosition::Pre);
    assert_eq!(
        chain_stages(
            1,
            StagePlacement::BeforeEffects,
            StagePlacement::Input,
            &nam,
            true,
            &StagePresence::default()
        ),
        [Comp, PreEq, Gate, Nam(0), Effect(0), Cab, PostEq]
    );
    assert_eq!(
        neighbour_stage(
            PreEq,
            1,
            &path_mix(StagePlacement::BeforeEffects, StagePlacement::Input, true),
            &nam,
            &StagePresence::default(),
            false
        ),
        Some(Comp),
        "a return starts at the compressor"
    );
    assert_eq!(
        neighbour_stage(
            Pitch,
            1,
            &path_mix(StagePlacement::BeforeEffects, StagePlacement::Input, true),
            &nam,
            &StagePresence::default(),
            true
        ),
        None,
        "not in a return's chain"
    );
    assert_eq!(
        neighbour_stage(
            Pitch,
            1,
            &path_mix(StagePlacement::BeforeEffects, StagePlacement::Input, false),
            &nam,
            &StagePresence::default(),
            true
        ),
        Some(Comp)
    );
}

#[test]
fn the_double_is_first_and_not_on_a_return() {
    use super::{chain_stages, neighbour_stage, ChainStage::*};
    use rigwerk_audio::{NamPosition, StagePlacement};
    let nam = one_block(NamPosition::Pre);
    assert_eq!(
        chain_stages(
            0,
            StagePlacement::Output,
            StagePlacement::Input,
            &nam,
            false,
            &StagePresence::default(),
        )[..2],
        [Double, Pitch]
    );
    assert!(!chain_stages(
        0,
        StagePlacement::Output,
        StagePlacement::Input,
        &nam,
        true,
        &StagePresence::default(),
    )
    .contains(&Double));
    assert_eq!(
        neighbour_stage(
            Double,
            0,
            &path_mix(StagePlacement::Output, StagePlacement::Input, true),
            &nam,
            &StagePresence::default(),
            true
        ),
        None,
        "not in a return's chain"
    );
}

#[test]
fn the_double_stage_switches_on_and_off_and_keeps_its_settings() {
    use super::ChainStage;
    use rigwerk_audio::DoubleSettings;
    let mut app = crate::app::blank_app();
    assert!(!app.stage_on(0, ChainStage::Double), "off by default");
    app.set_path_double(DoubleSettings {
        delay_ms: 35.0,
        ..DoubleSettings::default()
    });
    app.set_stage_on(0, ChainStage::Double, true);
    assert!(app.stage_on(0, ChainStage::Double));
    assert_eq!(
        app.engine.shared.path(0).mix().double,
        app.path().mix.double
    );
    app.set_stage_on(0, ChainStage::Double, false);
    assert!(!app.stage_on(0, ChainStage::Double));
    assert_eq!(app.path().mix.double.delay_ms, 35.0);
}

#[test]
fn the_compressor_sits_where_its_placement_says() {
    use super::{chain_stages, ChainStage::*};
    use rigwerk_audio::{NamPosition, StagePlacement};
    let nam = one_block(NamPosition::Pre);
    let chain = |slot| {
        chain_stages(
            1,
            StagePlacement::Output,
            slot,
            &nam,
            false,
            &StagePresence::default(),
        )
    };
    assert_eq!(
        chain(StagePlacement::Input),
        [
            Double,
            Pitch,
            Comp,
            PreEq,
            Nam(0),
            Effect(0),
            Cab,
            Gate,
            PostEq
        ]
    );
    assert_eq!(
        chain(StagePlacement::AfterEffects),
        [
            Double,
            Pitch,
            PreEq,
            Nam(0),
            Effect(0),
            Comp,
            Cab,
            Gate,
            PostEq
        ]
    );
    let output = chain(StagePlacement::Output);
    assert_eq!(
        output,
        [
            Double,
            Pitch,
            PreEq,
            Nam(0),
            Effect(0),
            Cab,
            Comp,
            Gate,
            PostEq
        ]
    );
    let comp = output.iter().position(|stage| *stage == Comp).unwrap();
    let cab = output.iter().position(|stage| *stage == Cab).unwrap();
    let gate = output.iter().position(|stage| *stage == Gate).unwrap();
    assert_eq!(comp, cab + 1, "the compressor follows the cab");
    assert_eq!(comp + 1, gate, "the compressor precedes the gate");
}

#[test]
fn the_compressor_stage_switches_on_and_off_and_keeps_its_settings() {
    use super::ChainStage;
    use rigwerk_audio::CompressorSettings;
    let mut app = crate::app::blank_app();
    assert!(!app.stage_on(0, ChainStage::Comp), "off by default");
    app.set_path_compressor(CompressorSettings {
        ratio: 8.0,
        ..CompressorSettings::default()
    });
    app.set_stage_on(0, ChainStage::Comp, true);
    assert!(app.stage_on(0, ChainStage::Comp));
    assert_eq!(app.path().mix.compressor.ratio, 8.0);
    assert_eq!(
        app.engine.shared.path(0).mix().compressor,
        app.path().mix.compressor
    );
    app.set_stage_on(0, ChainStage::Comp, false);
    assert!(!app.stage_on(0, ChainStage::Comp));
    assert_eq!(app.path().mix.compressor.ratio, 8.0);
}

#[test]
fn placements_name_the_shown_row_on_the_effects_side() {
    use super::{placement_spot, ChainStage::*, PlacementSpot::*};
    use rigwerk_audio::{NamPosition, NamStack, StagePlacement::*};
    let all = StagePresence::default();
    let empty = NamStack::default();
    let spot = |placement, nam: &NamStack, shown: &StagePresence| {
        placement_spot(placement, nam, false, shown)
    };
    assert_eq!(spot(Input, &empty, &all), Before(PreEq));
    assert_eq!(spot(BeforeEffects, &empty, &all), Before(Nam(0)));
    assert_eq!(spot(AfterEffects, &empty, &all), After(Effect(0)));
    assert_eq!(spot(Output, &empty, &all), After(Cab));

    let post = one_block(NamPosition::Post);
    assert_eq!(spot(BeforeEffects, &post, &all), Before(Effect(0)));
    assert_eq!(spot(AfterEffects, &post, &all), After(Effect(0)));

    let no_cab = StagePresence { cab: false, ..all };
    assert_eq!(spot(Output, &post, &no_cab), After(Nam(0)));
    assert_eq!(spot(Output, &empty, &no_cab), Before(PostEq));
    let no_tail = StagePresence {
        post_eq: false,
        ..no_cab
    };
    assert_eq!(spot(Output, &empty, &no_tail), AtOutput);
}

#[test]
fn without_the_pre_eq_the_input_names_its_other_side() {
    use super::{placement_spot, ChainStage::*, PlacementSpot::*};
    use rigwerk_audio::{NamStack, StagePlacement::*};
    let empty = NamStack::default();
    let shown = StagePresence {
        pre_eq: false,
        ..StagePresence::default()
    };
    assert_eq!(placement_spot(Input, &empty, false, &shown), After(Pitch));
    assert_eq!(
        placement_spot(BeforeEffects, &empty, false, &shown),
        Before(Nam(0))
    );
    assert_eq!(placement_spot(Input, &empty, true, &shown), AtInput);
    let bare = StagePresence {
        double: false,
        pitch: false,
        ..shown
    };
    assert_eq!(placement_spot(Input, &empty, false, &bare), AtInput);
}

#[test]
fn no_two_placements_read_alike_and_the_movers_are_never_named() {
    use super::{placement_spot, ChainStage, PlacementSpot, PLACEMENTS};
    use rigwerk_audio::{NamPosition, NamStack};
    let both = {
        let mut stack = one_block(NamPosition::Pre);
        stack.push(rigwerk_audio::NamBlockControls {
            id: 1,
            position: NamPosition::Post,
            ..rigwerk_audio::NamBlockControls::default()
        });
        stack
    };
    let stacks = [
        NamStack::default(),
        one_block(NamPosition::Pre),
        one_block(NamPosition::Post),
        both,
    ];
    for bits in 0..1u32 << 7 {
        let bit = |n: u32| bits & (1 << n) != 0;
        let shown = StagePresence {
            double: bit(0),
            pitch: bit(1),
            compressor: bit(2),
            gate: bit(3),
            cab: bit(4),
            pre_eq: bit(5),
            post_eq: bit(6),
        };
        for nam in &stacks {
            for is_return in [false, true] {
                let spots =
                    PLACEMENTS.map(|placement| placement_spot(placement, nam, is_return, &shown));
                for (index, spot) in spots.iter().enumerate() {
                    assert!(
                        !spots[index + 1..].contains(spot),
                        "{spots:?} for {shown:?}"
                    );
                    if let PlacementSpot::Before(stage) | PlacementSpot::After(stage) = spot {
                        assert!(shown.shows(*stage), "{spot:?} for {shown:?}");
                        assert!(!matches!(stage, ChainStage::Comp | ChainStage::Gate));
                        assert!(
                            !is_return || !matches!(stage, ChainStage::Double | ChainStage::Pitch)
                        );
                    }
                }
            }
        }
    }
}
