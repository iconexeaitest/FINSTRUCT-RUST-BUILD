//! The folder of each client: client, then financial year, then what kind of file it is.
use crate::model::{Client, Res};
use rusqlite::Connection;
use std::path::{Path, PathBuf};

/// Where a finished file belongs inside the folder of a year.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    TrialBalance,
    WorkingPapers,
    Statements,
    Reports,
}

const KINDS: [(Kind, &str); 4] =
    [(Kind::TrialBalance, "Trial balance"), (Kind::WorkingPapers, "Working papers"), (Kind::Statements, "Financial statements"), (Kind::Reports, "Reports")];

/// A name that Windows accepts for a folder or a file.
pub fn safe(name: &str) -> String {
    let t: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let t = t.chars().take(100).collect::<String>().trim_end_matches(['.', ' ']).to_string();
    let first = t.split('.').next().unwrap_or("").to_uppercase();
    let taken = ["CON", "PRN", "AUX", "NUL"].contains(&first.as_str())
        || (first.len() == 4 && (first.starts_with("COM") || first.starts_with("LPT")) && first.ends_with(|c: char| c.is_ascii_digit()));
    if t.is_empty() || taken {
        format!("Client {t}").trim().to_string()
    } else {
        t
    }
}

/// The same for a file. A long name is cut before its ending, so that it still opens in its program.
pub fn safe_file(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if (1..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric()) => format!("{}.{ext}", safe(stem)),
        _ => safe(name),
    }
}

/// The folder that is offered: "Clients", then the client's name, beside the data. None while the data is only in memory.
pub fn usual(c: &Connection, name: &str) -> Option<PathBuf> {
    let db = c.path().filter(|p| !p.is_empty())?;
    Some(Path::new(db).parent()?.join("Clients").join(safe(name)))
}

pub fn of(c: &Connection, client: &Client) -> Option<PathBuf> {
    if client.folder.is_empty() {
        usual(c, &client.name)
    } else {
        Some(PathBuf::from(&client.folder))
    }
}

pub fn year(c: &Connection, client: &Client, year_end: i32, kind: Kind) -> Option<PathBuf> {
    let sub = KINDS.iter().find(|k| k.0 == kind).map_or("", |k| k.1);
    Some(of(c, client)?.join(format!("FY {}-{:02}", year_end - 1, year_end % 100)).join(sub))
}

/// Makes the folders of a client, and of a year with its four parts.
pub fn make(c: &Connection, client: &Client, year_end: Option<i32>) -> Res<()> {
    let Some(base) = of(c, client) else { return Ok(()) };
    let folders: Vec<PathBuf> = match year_end {
        Some(y) => KINDS.iter().filter_map(|k| year(c, client, y, k.0)).collect(),
        None => vec![base.clone()],
    };
    for f in folders {
        std::fs::create_dir_all(&f).map_err(|e| format!("The client's folder {} could not be made: {e}. Choose another one on C1", f.display()))?;
    }
    Ok(())
}

/// Encrypts a saved file with the Windows sign-in of the person (EFS). Windows Home and many network drives cannot, and
/// then the person is told that the file lies there as it is.
pub fn protect(file: &Path) -> Res<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = file.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        // SAFETY: the name ends with a zero and outlives the call.
        if unsafe { windows_sys::Win32::Storage::FileSystem::EncryptFileW(wide.as_ptr()) } != 0 {
            return Ok(());
        }
    }
    Err(format!("Windows could not encrypt it, so {} is saved but not encrypted. Keep it on an encrypted drive", file.display()))
}

/// Saves under the name, or the name with a number when it is taken by another file. The same content is not saved twice.
pub fn keep(folder: &Path, name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    use std::io::Write;
    std::fs::create_dir_all(folder)?;
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, "txt"));
    let mut n = 1;
    loop {
        let file = folder.join(if n == 1 { format!("{stem}.{ext}") } else { format!("{stem} ({n}).{ext}") });
        match std::fs::File::create_new(&file) {
            Ok(mut f) => return f.write_all(bytes).map(|()| file),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if std::fs::metadata(&file).is_ok_and(|m| m.len() == bytes.len() as u64) && std::fs::read(&file).is_ok_and(|b| b == bytes) {
                    return Ok(file);
                }
                n += 1;
            }
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{safe, safe_file};

    #[test]
    fn a_client_name_becomes_a_folder_that_windows_takes() {
        assert_eq!(safe("M/s. A & B: \"Traders\" "), "M s. A & B Traders");
        assert_eq!(safe("Rao & Co."), "Rao & Co");
        assert_eq!((safe("con"), safe("../..")), ("Client con".into(), "Client".into()));
        assert_eq!(safe(&format!("{} b", "a".repeat(99))), "a".repeat(99));
        assert_eq!(safe_file(&format!("{}/x.xlsx", "a".repeat(150))), format!("{}.xlsx", "a".repeat(100)));
        assert_eq!((safe_file("TB.csv"), safe_file("con.csv"), safe_file("../..")), ("TB.csv".into(), "Client con.csv".into(), "Client".into()));
    }
}
