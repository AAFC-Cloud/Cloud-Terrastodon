/// A follower keeps the execution lease and in-memory shell between turns.
#[derive(Clone, Copy)]
pub enum ChatDriveMode {
    Step,
    Wait {
        follow: bool,
        yield_on_approval: bool,
    },
    Gui,
}
