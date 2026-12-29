use anyhow::{Context, Result, ensure};
use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};

pub fn path_file() -> Result<PathBuf> {
    path_file_for("tubeselect")
}

pub fn legacy_path_file() -> Result<PathBuf> {
    path_file_for("youtube-tui")
}

fn path_file_for(app: &str) -> Result<PathBuf> {
    Ok(dirs::config_dir()
        .context("Configuration directory unavailable")?
        .join(app)
        .join("database.path"))
}

pub fn download_path_file() -> Result<PathBuf> {
    Ok(path_file()?.with_file_name("downloads.path"))
}

pub fn default_download_directory() -> Result<PathBuf> {
    dirs::download_dir()
        .or_else(|| dirs::home_dir().map(|home| home.join("Downloads")))
        .context("Downloads folder unavailable")
}

pub fn validate_download_directory(path: &Path) -> Result<()> {
    let metadata = fs::metadata(path)
        .with_context(|| format!("Cannot access folder: {}", path.display()))?;
    ensure!(metadata.is_dir(), "The path is not a folder");
    Ok(())
}

pub fn load(file: &Path) -> Result<Option<PathBuf>> {
    match fs::read_to_string(file) {
        Ok(contents) => {
            let path = PathBuf::from(contents);
            ensure!(path.is_absolute(), "The saved path is not absolute");
            Ok(Some(path))
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

pub fn save(file: &Path, value: &Path) -> Result<()> {
    let directory = file
        .parent()
        .context("Missing configuration directory")?;
    let path = value.to_str().context("Invalid path")?;
    fs::create_dir_all(directory)?;
    let mut temp = tempfile::NamedTempFile::new_in(directory)?;
    temp.write_all(path.as_bytes())?;
    temp.as_file().sync_all()?;
    temp.persist(file)?;
    Ok(())
}
