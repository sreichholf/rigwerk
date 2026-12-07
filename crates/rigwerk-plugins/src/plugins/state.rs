#[derive(Debug, PartialEq, Eq)]
pub enum StateSave {
    Saved(Vec<u8>),
    /// No state extension, or the save failed.
    Unavailable,
    /// Pending values, a wrong thread or a temporary failure.  Try the next save.
    Deferred,
}
