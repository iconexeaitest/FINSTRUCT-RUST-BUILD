//! Windows that the system draws: a message, a question, the choice of a folder.
use std::path::{Path, PathBuf};

#[cfg(windows)]
mod drawn {
    use super::*;
    use rfd::{FileDialog, MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};

    pub fn tell(problem: &str) {
        MessageDialog::new().set_level(MessageLevel::Error).set_title("FinStruct could not start").set_description(problem).show();
    }
    pub fn folder(title: &str) -> Option<PathBuf> {
        FileDialog::new().set_title(title).pick_folder()
    }
    /// The data is not in its folder. Yes: look again. No: show where it is. Nothing: stop.
    pub fn look_again(place: &Path) -> Option<bool> {
        let text = format!(
            "The data should be in {}.\n\nIf the folder is on a drive, connect the drive and choose Yes to look again.\nIf the folder was moved, choose No and show where it is now.",
            place.display()
        );
        match MessageDialog::new()
            .set_level(MessageLevel::Warning)
            .set_title("FinStruct cannot find its data")
            .set_description(text)
            .set_buttons(MessageButtons::YesNoCancel)
            .show()
        {
            MessageDialogResult::Yes => Some(true),
            MessageDialogResult::No => Some(false),
            _ => None,
        }
    }
}

/// Other systems are for development: a message goes to the terminal and nothing is chosen.
#[cfg(not(windows))]
mod drawn {
    use super::*;
    pub fn tell(problem: &str) {
        eprintln!("FinStruct could not start. {problem}");
    }
    pub fn folder(_: &str) -> Option<PathBuf> {
        None
    }
    pub fn look_again(_: &Path) -> Option<bool> {
        None
    }
}

pub use drawn::*;
