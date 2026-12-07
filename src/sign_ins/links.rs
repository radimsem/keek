use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

/// Files SQLite opens beside a database.
const SQLITE_COMPANIONS: [&str; 3] = ["-journal", "-wal", "-shm"];

/// The first of `relative`'s components below `base` that is a symbolic link, relative to `base`.
/// A sandbox session can plant links in the folders it keeps, and keek must not follow them out.
/// A missing component ends the walk, since keek creates it as a real file or folder.
pub(super) fn first_link(base: &Path, relative: &Path) -> io::Result<Option<PathBuf>> {
    let mut walked = PathBuf::new();
    for component in relative.components() {
        walked.push(component);
        match base.join(&walked).symlink_metadata() {
            Ok(metadata) if metadata.file_type().is_symlink() => return Ok(Some(walked)),
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        }
    }
    Ok(None)
}

/// `first_link` for the SQLite database `db` and the files SQLite opens beside it.
pub(super) fn first_link_in_store(base: &Path, db: &Path) -> io::Result<Option<PathBuf>> {
    if let Some(link) = first_link(base, db)? {
        return Ok(Some(link));
    }
    for suffix in SQLITE_COMPANIONS {
        let mut companion = OsString::from(db);
        companion.push(suffix);
        if let Some(link) = first_link(base, Path::new(&companion))? {
            return Ok(Some(link));
        }
    }
    Ok(None)
}
