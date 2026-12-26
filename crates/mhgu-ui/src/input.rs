/// High-level navigation and interaction input dispatched into a UI state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    MoveUp,
    MoveDown,
    MoveLeft,
    MoveRight,
    PrevTab,
    NextTab,
    PrevPage,
    NextPage,
    Confirm,
    Cancel,
}
