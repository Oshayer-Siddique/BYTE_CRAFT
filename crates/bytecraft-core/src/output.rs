use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use tempfile::{Builder, TempDir, TempPath};

/// A single output staged privately on the destination filesystem.
pub struct StagedOutput {
    path: TempPath,
    destination: PathBuf,
    _directory: TempDir,
}

impl StagedOutput {
    pub fn new(destination: &Path) -> io::Result<Self> {
        let name = destination.file_name().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "output needs a file name")
        })?;
        let parent = destination
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .canonicalize()?;
        let destination = parent.join(name);
        match fs::symlink_metadata(&destination) {
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "output exists",
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }

        let directory = Builder::new().prefix(".bytecraft-").tempdir_in(parent)?;
        let path = Builder::new()
            .prefix("output-")
            .tempfile_in(directory.path())?
            .into_temp_path();
        Ok(Self {
            path,
            destination,
            _directory: directory,
        })
    }

    /// Write candidate bytes here, then close the writer before publishing.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The filesystem resolves collisions at publication, including paths
    /// created after staging began. Both failure and success clean up staging.
    pub fn validate_and_publish<T, E>(
        self,
        validate: impl FnOnce(&Path) -> Result<T, E>,
    ) -> Result<(PathBuf, T), E>
    where
        E: From<io::Error>,
    {
        if !fs::symlink_metadata(&self.path)?.is_file() {
            return Err(
                io::Error::new(io::ErrorKind::InvalidData, "output is not a regular file").into(),
            );
        }
        let result = validate(&self.path)?;
        self.path
            .persist_noclobber(&self.destination)
            .map_err(|error| error.error)?;
        Ok((self.destination, result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publishes_only_after_validation_and_cleans_up_the_workspace() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let destination = directory.path().join("résultat file.pdf");
        let output = StagedOutput::new(&destination)?;
        let staging = output.path().parent().unwrap().to_path_buf();
        fs::write(output.path(), b"candidate")?;
        let (published, bytes) = output.validate_and_publish(|path| fs::read(path))?;
        assert_eq!(published, destination.canonicalize()?);
        assert_eq!(bytes, b"candidate");
        assert_eq!(fs::read(published)?, bytes);
        assert!(!staging.exists());
        Ok(())
    }

    #[test]
    fn keeps_existing_output_even_when_it_appears_during_validation() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let destination = directory.path().join("output.pdf");
        let output = StagedOutput::new(&destination)?;
        fs::write(output.path(), b"candidate")?;
        let result = output.validate_and_publish(|_| fs::write(&destination, b"existing"));
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&destination)?, b"existing");
        assert_eq!(directory.path().read_dir()?.count(), 1);
        assert_eq!(
            StagedOutput::new(&destination).err().unwrap().kind(),
            io::ErrorKind::AlreadyExists
        );
        Ok(())
    }

    #[test]
    fn failed_validation_and_abandoned_output_leave_no_files() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let destination = directory.path().join("output.pdf");
        let output = StagedOutput::new(&destination)?;
        fs::write(output.path(), b"invalid")?;
        let result = output.validate_and_publish(|_| {
            Err::<(), _>(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid content",
            ))
        });
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidData);
        drop(StagedOutput::new(&destination)?);
        assert_eq!(directory.path().read_dir()?.count(), 0);
        Ok(())
    }
}
