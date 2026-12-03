//! A stage's place in its path's chain.  Each stage clamps it to the
//! placements it allows, so the audio side never sees the others.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StagePlacement {
    /// Before the pre EQ, or the input when that EQ is removed.
    Input,
    /// After the pre EQ when present, before the NAM pre blocks and the
    /// effects.
    BeforeEffects,
    /// After the effects group, before the NAM post blocks.
    AfterEffects,
    /// After the cab, before the post gate and the post EQ.
    Output,
}
