//! Which built-in stages a path shows.  Hiding one is not deleting it:
//! its settings stay, and showing it again brings it back off.

use crate::app::chain::ChainStage;
use rigwerk_audio::PathMix;
use serde::{Deserialize, Serialize};

/// One flag per built-in stage.  NAM blocks and effects have their own
/// add and remove.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct StagePresence {
    pub(crate) double: bool,
    pub(crate) pitch: bool,
    pub(crate) compressor: bool,
    pub(crate) gate: bool,
    pub(crate) cab: bool,
    pub(crate) pre_eq: bool,
    pub(crate) post_eq: bool,
}

impl Default for StagePresence {
    fn default() -> Self {
        Self {
            double: true,
            pitch: true,
            compressor: true,
            gate: true,
            cab: true,
            pre_eq: true,
            post_eq: true,
        }
    }
}

impl StagePresence {
    /// Whether `stage` has a row.  A NAM block and an effect always do:
    /// they are removed by their own controls, not by presence.
    pub(crate) fn shows(self, stage: ChainStage) -> bool {
        match stage {
            ChainStage::Double => self.double,
            ChainStage::Pitch => self.pitch,
            ChainStage::Comp => self.compressor,
            ChainStage::PreEq => self.pre_eq,
            ChainStage::Gate => self.gate,
            ChainStage::Cab => self.cab,
            ChainStage::PostEq => self.post_eq,
            ChainStage::Nam(_) | ChainStage::Effect(_) => true,
        }
    }

    /// Hides or shows a built-in stage.  NAM blocks and effects are not
    /// presence-controlled.
    pub(crate) fn set(&mut self, stage: ChainStage, shown: bool) -> bool {
        let flag = match stage {
            ChainStage::Double => &mut self.double,
            ChainStage::Pitch => &mut self.pitch,
            ChainStage::Comp => &mut self.compressor,
            ChainStage::PreEq => &mut self.pre_eq,
            ChainStage::Gate => &mut self.gate,
            ChainStage::Cab => &mut self.cab,
            ChainStage::PostEq => &mut self.post_eq,
            ChainStage::Nam(_) | ChainStage::Effect(_) => return false,
        };
        if *flag == shown {
            false
        } else {
            *flag = shown;
            true
        }
    }

    /// For `skip_serializing_if`: an untouched path writes no `shown`.
    pub(crate) fn all_shown(&self) -> bool {
        *self == Self::default()
    }

    /// Clears the `enabled` of every hidden built-in.  A hidden stage must
    /// never reach the audio thread on.
    pub(crate) fn disable_hidden(&self, mix: &mut PathMix) {
        if !self.double {
            mix.double.enabled = false;
        }
        if !self.pitch {
            mix.pitch.enabled = false;
        }
        if !self.compressor {
            mix.compressor.enabled = false;
        }
        if !self.gate {
            mix.gate.enabled = false;
        }
        if !self.cab {
            mix.cab.enabled = false;
        }
        if !self.pre_eq {
            mix.eqs[0].enabled = false;
        }
        if !self.post_eq {
            mix.eqs[1].enabled = false;
        }
    }
}

#[cfg(test)]
mod tests;
