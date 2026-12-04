//! The double and then the pitch shifter come first, except on a return,
//! which runs neither.
//! The compressor, the gate and each NAM block sit where their slot says;
//! at the output the compressor comes before the gate.  The cabinet always
//! sits after the effects and the NAM blocks.  A stage the path hides has
//! no row.

use rigwerk_audio::{EqSlot, NamPosition, NamStack, PathMix, StagePlacement};

use crate::app::presence::StagePresence;

/// One stage of a path's chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChainStage {
    Double,
    Pitch,
    Comp,
    PreEq,
    Gate,
    Nam(usize),
    Effect(usize),
    Cab,
    PostEq,
}

impl ChainStage {
    /// The built-in stage's name in the log.
    pub(crate) fn label(self) -> Option<&'static str> {
        Some(match self {
            Self::Double => "Double",
            Self::Pitch => "Pitch",
            Self::Comp => "Compressor",
            Self::PreEq => "Pre EQ",
            Self::Gate => "Gate",
            Self::Cab => "Cab",
            Self::PostEq => "Post EQ",
            Self::Nam(_) | Self::Effect(_) => return None,
        })
    }
}

pub(crate) fn chain_stages(
    effects: usize,
    gate: StagePlacement,
    compressor: StagePlacement,
    nam: &NamStack,
    is_return: bool,
    shown: &StagePresence,
) -> Vec<ChainStage> {
    let mut stages = Vec::with_capacity(effects + nam.count() + 8);
    if !is_return {
        if shown.double {
            stages.push(ChainStage::Double);
        }
        if shown.pitch {
            stages.push(ChainStage::Pitch);
        }
    }
    // A return's input is its send sum, so it still gets the compressor.
    if compressor == StagePlacement::Input && shown.compressor {
        stages.push(ChainStage::Comp);
    }
    if shown.pre_eq {
        stages.push(ChainStage::PreEq);
    }
    if gate == StagePlacement::BeforeEffects && shown.gate {
        stages.push(ChainStage::Gate);
    }
    // An empty stack still gets one row: the sheet's way in.
    let pre: Vec<usize> = nam
        .in_position(NamPosition::Pre)
        .map(|(index, _)| index)
        .collect();
    let post: Vec<usize> = nam
        .in_position(NamPosition::Post)
        .map(|(index, _)| index)
        .collect();
    let pre = if nam.is_empty() { vec![0] } else { pre };
    stages.extend(pre.into_iter().map(ChainStage::Nam));
    stages.extend((0..effects).map(ChainStage::Effect));
    if compressor == StagePlacement::AfterEffects && shown.compressor {
        stages.push(ChainStage::Comp);
    }
    stages.extend(post.into_iter().map(ChainStage::Nam));
    if shown.cab {
        stages.push(ChainStage::Cab);
    }
    if compressor == StagePlacement::Output && shown.compressor {
        stages.push(ChainStage::Comp);
    }
    if gate == StagePlacement::Output && shown.gate {
        stages.push(ChainStage::Gate);
    }
    if shown.post_eq {
        stages.push(ChainStage::PostEq);
    }
    stages
}

pub(crate) fn neighbour_stage(
    current: ChainStage,
    effects: usize,
    mix: &PathMix,
    nam: &NamStack,
    shown: &StagePresence,
    forward: bool,
) -> Option<ChainStage> {
    let stages = chain_stages(
        effects,
        mix.gate.slot,
        mix.compressor.slot,
        nam,
        mix.is_return(),
        shown,
    );
    let at = stages.iter().position(|stage| *stage == current)?;
    if forward {
        stages.get(at + 1).copied()
    } else {
        at.checked_sub(1)
            .and_then(|before| stages.get(before).copied())
    }
}

/// A placement, named by a row the path shows beside it.  The gate and the
/// compressor are never that row: they move, and the same placement must
/// read alike in both sheets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlacementSpot {
    Before(ChainStage),
    After(ChainStage),
    /// No row shows on the input side.
    AtInput,
    /// No row shows on the output side.
    AtOutput,
}

const PLACEMENTS: [StagePlacement; 4] = [
    StagePlacement::Input,
    StagePlacement::BeforeEffects,
    StagePlacement::AfterEffects,
    StagePlacement::Output,
];

/// The row on the effects' side of `placement`, then the row on its other
/// side.
fn placement_sides(
    placement: StagePlacement,
    nam: &NamStack,
    is_return: bool,
    shown: &StagePresence,
) -> (PlacementSpot, PlacementSpot) {
    // The probe is the stage that allows `placement`; the other one is hidden.
    let probe = if placement == StagePlacement::BeforeEffects {
        ChainStage::Gate
    } else {
        ChainStage::Comp
    };
    let shown = StagePresence {
        gate: probe == ChainStage::Gate,
        compressor: probe == ChainStage::Comp,
        ..*shown
    };
    // The effects group has a row even when it is empty: one effect is it.
    let stages = chain_stages(1, placement, placement, nam, is_return, &shown);
    let Some(at) = stages.iter().position(|stage| *stage == probe) else {
        return (PlacementSpot::AtInput, PlacementSpot::AtOutput);
    };
    let input_side = at.checked_sub(1).map_or(PlacementSpot::AtInput, |before| {
        PlacementSpot::After(stages[before])
    });
    let output_side = stages.get(at + 1).map_or(PlacementSpot::AtOutput, |after| {
        PlacementSpot::Before(*after)
    });
    if stages[at..].contains(&ChainStage::Effect(0)) {
        (output_side, input_side)
    } else {
        (input_side, output_side)
    }
}

/// Names the row on the effects' side of `placement`.  When a placement
/// nearer the effects names the same row (nothing shows between them), this
/// one names its other side, so no two placements read alike.
pub(crate) fn placement_spot(
    placement: StagePlacement,
    nam: &NamStack,
    is_return: bool,
    shown: &StagePresence,
) -> PlacementSpot {
    let (near, far) = placement_sides(placement, nam, is_return, shown);
    let Some(index) = PLACEMENTS.iter().position(|other| *other == placement) else {
        return near;
    };
    let nearer = match near {
        PlacementSpot::Before(_) => &PLACEMENTS[index + 1..],
        _ => &PLACEMENTS[..index],
    };
    if nearer
        .iter()
        .any(|other| placement_sides(*other, nam, is_return, shown).0 == near)
    {
        far
    } else {
        near
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChainSelection {
    Double,
    Pitch,
    Comp,
    PreEq,
    /// The effect group header, not one plugin.
    Plugins,
    Plugin(usize),
    Gate,
    Nam(usize),
    Cab,
    PostEq,
    Output,
    /// 0 is the clock output.
    OutputDevice(usize),
}

impl ChainSelection {
    pub(crate) fn from_eq_edit(slot: EqSlot) -> Self {
        match slot {
            EqSlot::Pre => Self::PreEq,
            EqSlot::Post => Self::PostEq,
        }
    }

    pub(crate) fn eq_slot(self) -> Option<EqSlot> {
        match self {
            Self::PreEq => Some(EqSlot::Pre),
            Self::PostEq => Some(EqSlot::Post),
            _ => None,
        }
    }

    pub(crate) fn clamp(self, plugin_count: usize) -> Self {
        match self {
            Self::Plugin(_) if plugin_count == 0 => Self::Plugins,
            Self::Plugin(index) if index >= plugin_count => Self::Plugin(plugin_count - 1),
            other => other,
        }
    }

    pub(crate) fn clamp_nam(self, blocks: usize) -> Self {
        match self {
            Self::Nam(_) if blocks == 0 => Self::PreEq,
            Self::Nam(index) if index >= blocks => Self::Nam(blocks - 1),
            other => other,
        }
    }

    pub(crate) fn clamp_output(self, device_count: usize) -> Self {
        match self {
            Self::OutputDevice(index) if index >= device_count => Self::Output,
            other => other,
        }
    }

    /// Removing the selected effect selects the next one, or the previous
    /// when it was the last.  A later effect keeps its selection as it
    /// slides up.
    pub(crate) fn after_removal(self, removed: usize, plugin_count: usize) -> Self {
        match self {
            Self::Plugin(index) if index > removed => Self::Plugin(index - 1),
            other => other.clamp(plugin_count),
        }
    }

    pub(crate) fn from_stage(stage: ChainStage) -> Self {
        match stage {
            ChainStage::Double => Self::Double,
            ChainStage::Pitch => Self::Pitch,
            ChainStage::Comp => Self::Comp,
            ChainStage::PreEq => Self::PreEq,
            ChainStage::Gate => Self::Gate,
            ChainStage::Nam(index) => Self::Nam(index),
            ChainStage::Effect(index) => Self::Plugin(index),
            ChainStage::Cab => Self::Cab,
            ChainStage::PostEq => Self::PostEq,
        }
    }
}

impl crate::app::RigWerkApp {
    pub(crate) fn select_chain(&mut self, selection: ChainSelection) {
        self.chain_selected = selection;
        if let Some(slot) = selection.eq_slot() {
            self.eq_edit = slot;
        }
    }

    /// `None` without a path in `slot`.
    pub(crate) fn placement_spot(
        &self,
        slot: usize,
        placement: StagePlacement,
    ) -> Option<PlacementSpot> {
        let path = self.paths.get(slot)?.as_ref()?;
        Some(placement_spot(
            placement,
            &path.nam_stack(),
            path.mix.is_return(),
            &path.shown,
        ))
    }

    pub(crate) fn stage_on(&self, slot: usize, stage: ChainStage) -> bool {
        let Some(path) = self.paths.get(slot).and_then(Option::as_ref) else {
            return false;
        };
        match stage {
            ChainStage::Double => path.mix.double.enabled,
            ChainStage::Pitch => path.mix.pitch.enabled,
            ChainStage::Comp => path.mix.compressor.enabled,
            ChainStage::PreEq => path.mix.eqs[0].enabled,
            ChainStage::PostEq => path.mix.eqs[1].enabled,
            ChainStage::Gate => path.mix.gate.enabled,
            ChainStage::Nam(index) => path
                .nam
                .get(index)
                .is_some_and(|block| block.controls.enabled),
            ChainStage::Cab => path.mix.cab.enabled,
            ChainStage::Effect(index) => self
                .engine
                .plugin_views(slot)
                .get(index)
                .is_some_and(|view| !view.bypass),
        }
    }

    /// Off stages leave the chain while the hide option is on.  An empty
    /// NAM stack keeps its add row: that row is the way in, not a stage.
    pub(crate) fn stage_visible(&self, slot: usize, stage: ChainStage) -> bool {
        if !self.hide_disabled {
            return true;
        }
        let Some(path) = self.paths.get(slot).and_then(Option::as_ref) else {
            return false;
        };
        if matches!(stage, ChainStage::Nam(_)) && path.nam.is_empty() {
            return true;
        }
        // A bypassed pitch still has latency, but it is off as far as the
        // player hears it; the effects' bypass hides the same way.
        if matches!(stage, ChainStage::Pitch) {
            return path.mix.pitch.enabled && !path.mix.pitch.bypass;
        }
        self.stage_on(slot, stage)
    }

    pub(crate) fn toggle_hide_disabled(&mut self) {
        self.hide_disabled = !self.hide_disabled;
    }

    /// Off, the pitch shifter takes its latency with it.  An effect keeps
    /// its latency; the other stages keep their settings.
    pub(crate) fn set_stage_on(&mut self, slot: usize, stage: ChainStage, on: bool) {
        if let ChainStage::Effect(index) = stage {
            if self.paths.get(slot).is_some_and(Option::is_some) {
                self.set_plugin_bypass(slot, index, !on);
            }
            return;
        }
        let Some(path) = self.paths.get_mut(slot).and_then(Option::as_mut) else {
            return;
        };
        if on && !path.shown.shows(stage) {
            return;
        }
        match stage {
            ChainStage::Double => path.mix.double.enabled = on,
            ChainStage::Pitch => path.mix.pitch.enabled = on,
            ChainStage::Comp => path.mix.compressor.enabled = on,
            ChainStage::PreEq => path.mix.eqs[0].enabled = on,
            ChainStage::PostEq => path.mix.eqs[1].enabled = on,
            ChainStage::Gate => path.mix.gate.enabled = on,
            ChainStage::Nam(index) => {
                if let Some(block) = path.nam.get_mut(index) {
                    block.controls.enabled = on;
                }
            }
            ChainStage::Cab => path.mix.cab.enabled = on,
            ChainStage::Effect(_) => {}
        }
        self.push_paths_to_engine();
    }
}

#[cfg(test)]
mod tests;
