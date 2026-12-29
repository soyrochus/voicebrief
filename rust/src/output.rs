//! Pick unused names beside earlier results. Publish files without replacement,
//! even if another instance starts after we checked a name.
use std::{
    ffi::OsString,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use tempfile::NamedTempFile;

use crate::Transcript;

pub fn numbered(stem: &Path, number: usize) -> PathBuf {
    let mut name = stem.as_os_str().to_owned();
    if number > 0 {
        name.push(format!("_{number}"));
    }
    PathBuf::from(name)
}

pub fn with_suffix(stem: &Path, suffix: &str) -> PathBuf {
    let mut name = stem.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

pub fn fresh_dir(stem: &Path) -> Result<PathBuf> {
    for version in 0.. {
        let dir = numbered(stem, version);
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e).with_context(|| format!("Cannot create {}", dir.display())),
        }
    }
    unreachable!()
}

pub fn write_transcript(
    parent: &Path,
    source: &Path,
    prefix: &str,
    suffix: &str,
    text: String,
) -> Result<Transcript> {
    let mut filename = OsString::from(prefix);
    filename.push(source.file_stem().context("Missing file stem")?);
    let stem = parent.join(filename);
    ensure!(
        parent.is_dir(),
        "Output directory is unavailable: {}",
        parent.display()
    );
    let mut tmp = NamedTempFile::new_in(parent).context("Cannot create temporary transcript")?;
    tmp.write_all(text.as_bytes())
        .context("Cannot write transcript")?;
    tmp.flush()?;
    for version in 0.. {
        let path = with_suffix(&numbered(&stem, version), suffix);
        match tmp.persist_noclobber(&path) {
            Ok(_) => {
                return Ok(Transcript {
                    text,
                    text_path: path,
                });
            }
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => tmp = e.file,
            Err(e) => {
                return Err(e.error).with_context(|| format!("Cannot publish {}", path.display()));
            }
        }
    }
    unreachable!()
}
