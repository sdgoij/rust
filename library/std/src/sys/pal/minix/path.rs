//! Working directory, temp dir, and `PATH` splitting.

use crate::ffi::{OsStr, OsString};
use crate::io;
use crate::iter;
use crate::os::minix::ffi::{OsStrExt as _, OsStringExt as _};
use crate::path::{Path, PathBuf};
use crate::{fmt, slice};

pub fn chdir(path: &Path) -> io::Result<()> {
    let bytes = path.as_os_str().as_encoded_bytes();
    let r = minix_rt::chdir(bytes);
    if r < 0 {
        Err(io::Error::from_raw_os_error(-r as i32))
    } else {
        Ok(())
    }
}

/// The current working directory, recovered by walking up to the root and back
/// down (see `minix_std::fs::getcwd`).
///
/// The walk reports `ERANGE` when the buffer cannot hold the path, which is the
/// only reason to retry; it starts small because most paths are short and stops
/// at the port's own ceiling.
pub fn getcwd() -> io::Result<PathBuf> {
    let mut buf = vec![0u8; 256];
    loop {
        match minix_std::fs::getcwd(&mut buf) {
            Ok(len) => {
                let bytes = buf[..len].to_vec();
                return Ok(PathBuf::from(OsString::from_vec(bytes)));
            }
            Err(e)
                if e == minix_std::MinixErr::from_i32(minix_std::ERANGE)
                    && buf.len() < minix_std::fs::PATH_MAX =>
            {
                let next = (buf.len() * 2).min(minix_std::fs::PATH_MAX);
                buf.resize(next, 0);
            }
            Err(e) => return Err(io::Error::from_raw_os_error(e.0)),
        }
    }
}

pub fn temp_dir() -> PathBuf {
    PathBuf::from("/tmp")
}

const PATH_SEPARATOR: u8 = b':';

// This can't just be `impl Iterator` because that requires `'a` to be live on
// drop (see #146045).
pub type SplitPaths<'a> = iter::Map<
    slice::Split<'a, u8, impl FnMut(&u8) -> bool + 'static>,
    impl FnMut(&[u8]) -> PathBuf + 'static,
>;

#[define_opaque(SplitPaths)]
pub fn split_paths(unparsed: &OsStr) -> SplitPaths<'_> {
    fn is_separator(&b: &u8) -> bool {
        b == PATH_SEPARATOR
    }

    fn into_pathbuf(part: &[u8]) -> PathBuf {
        PathBuf::from(OsStr::from_bytes(part))
    }

    unparsed.as_bytes().split(is_separator).map(into_pathbuf)
}

/// A path segment to be joined already contains the separator.
#[derive(Debug)]
pub struct JoinPathsError;

pub fn join_paths<I, T>(paths: I) -> Result<OsString, JoinPathsError>
where
    I: Iterator<Item = T>,
    T: AsRef<OsStr>,
{
    let mut joined = Vec::new();

    for (i, path) in paths.enumerate() {
        let path = path.as_ref().as_bytes();
        if i > 0 {
            joined.push(PATH_SEPARATOR);
        }
        if path.contains(&PATH_SEPARATOR) {
            return Err(JoinPathsError);
        }
        joined.extend_from_slice(path);
    }
    Ok(OsString::from_vec(joined))
}

impl fmt::Display for JoinPathsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "path segment contains separator `{}`", char::from(PATH_SEPARATOR))
    }
}

impl crate::error::Error for JoinPathsError {}
