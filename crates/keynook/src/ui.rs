use crate::Outcome;

/// Open the full-screen key manager. Plain keynook opens it too.
///
/// Move with the arrow keys, press enter to copy a value, and ? for every key. Values never appear
/// on the screen until you press tab.
#[derive(clap::Args, Debug, Default)]
pub struct Ui {}

impl Ui {
    pub fn run(&self) -> Outcome {
        // The full-screen view is ported next; until then plain keynook lists the keys.
        crate::keys::List::default().run()
    }
}
