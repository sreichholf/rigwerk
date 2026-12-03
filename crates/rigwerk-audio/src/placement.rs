//! A stage's place in its path's chain.  Each stage clamps it to the
//! placements it allows, so the audio side never sees the others.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StagePlacement {
    /// Before the pre EQ.
    Input,
    /// After the pre EQ, before the pre gate and the NAM pre blocks.
    BeforeEffects,
    /// After the effects group, before the NAM post blocks.
    AfterEffects,
    /// After the cab, before the post gate and the post EQ.
    Output,
}
