//! Item 105: `ItemFiles::create`, the one new item file of `shipmaster item new`.
use crate::{ITEMS_DIR, ItemFiles};
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write as _};
use std::path::{Path, PathBuf};

/// Why the new item file was not written. Nothing that the call made is left.
#[derive(Debug)]
pub enum NewFileError {
    /// Entries of `docs/items` that take the id, `docs/items/<name>`, sorted.
    Taken(Vec<String>),
    /// `docs` or `docs/items` is not a folder inside the project's folder.
    NotInside,
    /// Making `docs` or `docs/items` failed.
    CreateFolder(io::Error),
    /// Listing `docs/items` failed.
    List(io::Error),
    /// Making the file failed.
    CreateFile(io::Error),
    /// Writing or syncing the file failed.
    WriteFile(io::Error),
}

impl ItemFiles {
    /// Writes `bytes` to the new file `docs/items/item-<id>-<slug>.md` of the project, whose
    /// path is canonical, making `docs` and `docs/items` when they are missing (choices 5 to
    /// 7). Returns the file relative to the project.
    pub fn create(&self, id: &str, slug: &str, bytes: &[u8]) -> Result<String, NewFileError> {
        let mut made = Vec::new();
        let result = self.create_in(id, slug, bytes, &mut made);
        if result.is_err() {
            for folder in made.iter().rev() {
                let _ = fs::remove_dir(folder);
            }
        }
        result
    }

    fn create_in(
        &self,
        id: &str,
        slug: &str,
        bytes: &[u8],
        made: &mut Vec<PathBuf>,
    ) -> Result<String, NewFileError> {
        for folder in ["docs", ITEMS_DIR] {
            let path = self.project.join(folder);
            match fs::symlink_metadata(&path) {
                Err(e) if e.kind() == ErrorKind::NotFound => match fs::create_dir(&path) {
                    Ok(()) => made.push(path),
                    // Another call made it in between: it is checked like one that was there.
                    Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                        if !self.inside(&path) {
                            return Err(NewFileError::NotInside);
                        }
                    }
                    Err(e) => return Err(NewFileError::CreateFolder(e)),
                },
                Err(e) => return Err(NewFileError::CreateFolder(e)),
                Ok(_) if !self.inside(&path) => return Err(NewFileError::NotInside),
                Ok(_) => {}
            }
        }
        let items = self.project.join(ITEMS_DIR);
        let prefix = format!("item-{id}-");
        let mut taken = Vec::new();
        for entry in fs::read_dir(&items).map_err(NewFileError::List)? {
            let name = entry.map_err(NewFileError::List)?.file_name();
            let name = name.to_string_lossy();
            if name.starts_with(&prefix) && name.ends_with(".md") {
                taken.push(format!("{ITEMS_DIR}/{name}"));
            }
        }
        if !taken.is_empty() {
            taken.sort();
            return Err(NewFileError::Taken(taken));
        }
        let file = format!("{ITEMS_DIR}/item-{id}-{slug}.md");
        let path = self.project.join(&file);
        let mut handle = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(handle) => handle,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                return Err(NewFileError::Taken(vec![file]));
            }
            Err(e) => return Err(NewFileError::CreateFile(e)),
        };
        if let Err(e) = handle.write_all(bytes).and_then(|()| handle.sync_all()) {
            drop(handle);
            let _ = fs::remove_file(&path);
            return Err(NewFileError::WriteFile(e));
        }
        Ok(file)
    }

    /// Whether `path` is a folder inside the project's folder once links are followed.
    fn inside(&self, path: &Path) -> bool {
        fs::canonicalize(path).is_ok_and(|real| real.is_dir() && real.starts_with(&self.project))
    }
}
