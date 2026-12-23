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
    pub fn save(folder: &Path, name: &str) -> Option<PathBuf> {
        let kind = name.rsplit_once('.').map_or("", |n| n.1);
        FileDialog::new().set_title("Save the file").set_directory(folder).set_file_name(name).add_filter(kind.to_uppercase(), &[kind]).save_file()
    }
    /// Opens a page in the person's own browser. The caller takes the address from the library.
    pub fn show(address: &str) -> Result<(), String> {
        let system = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        std::process::Command::new(Path::new(&system).join("System32").join("rundll32.exe"))
            .args(["url.dll,FileProtocolHandler", address])
            .spawn()
            .map(|_| ())
            .map_err(|_| "Your browser could not be opened. Copy the link instead".into())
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
    pub fn save(folder: &Path, name: &str) -> Option<PathBuf> {
        Some(folder.join(name))
    }
    pub fn show(address: &str) -> Result<(), String> {
        eprintln!("Open {address}");
        Ok(())
    }
    pub fn look_again(_: &Path) -> Option<bool> {
        None
    }
}

pub use drawn::*;
