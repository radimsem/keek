use super::SandboxError;
use std::{fs, io, path::Path};

pub(super) fn prepare(home: &Path, session_dir: &Path) -> Result<(), SandboxError> {
    let path = home.join(".config/omarchy/shell.json");
    let mut shell: serde_json::Value = match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => serde_json::json!({}),
        Err(error) => return Err(error.into()),
    };
    let object = shell.as_object_mut().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "shell.json must contain an object",
        )
    })?;
    let idle = object
        .entry("idle")
        .or_insert_with(|| serde_json::json!({}));
    let idle = idle.as_object_mut().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "shell.json idle must contain an object",
        )
    })?;
    idle.insert("screensaver".to_owned(), 0.into());
    idle.insert("lock".to_owned(), 0.into());
    fs::write(
        session_dir.join("shell.json"),
        serde_json::to_vec_pretty(&shell)?,
    )?;
    Ok(())
}
