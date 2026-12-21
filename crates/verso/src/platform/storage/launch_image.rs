//! Read-only comparison for the trusted launcher's ordinary installed slot.
//! Only the launcher can authorize a digest. An equal file grants no authority.
use std::fs::{File, Metadata, OpenOptions};
use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

use anyhow::{Result, ensure};

const BLOCK: usize = 128 * 1024;

pub(crate) fn check_launch_image() -> Result<()> {
    // On Kindle the kernel supplies the actual running inode, independent
    // of argv[0]. The launcher sets the working directory to the app root.
    #[cfg(target_os = "linux")]
    let pinned = File::open("/proc/self/exe")?;
    #[cfg(not(target_os = "linux"))]
    let pinned = File::open(std::env::current_exe()?)?;
    compare(pinned, Path::new("verso-redesign"))
}

fn stamp(m: &Metadata) -> (u64, u64, u64, i64, i64, i64, i64) {
    (m.dev(), m.ino(), m.len(), m.mtime(), m.mtime_nsec(), m.ctime(), m.ctime_nsec())
}

fn compare(mut pinned: File, installed: &Path) -> Result<()> {
    let mut live = OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(installed)?;
    let (a, b) = (pinned.metadata()?, live.metadata()?);
    ensure!(a.is_file() && b.is_file() && a.len() != 0 && a.len() == b.len());
    ensure!((a.dev(), a.ino()) != (b.dev(), b.ino()));

    // Metadata can reject a file, never accept it. Check every byte and EOF
    // on both descriptors, including the final, possibly partial block.
    let mut left = a.len();
    let (mut x, mut y) = (vec![0; BLOCK], vec![0; BLOCK]);
    while left > 0 {
        let n = left.min(BLOCK as u64) as usize;
        pinned.read_exact(&mut x[..n])?;
        live.read_exact(&mut y[..n])?;
        ensure!(x[..n] == y[..n]);
        left -= n as u64;
    }
    ensure!(pinned.read(&mut x[..1])? == 0 && live.read(&mut y[..1])? == 0);
    ensure!(stamp(&pinned.metadata()?) == stamp(&a));
    ensure!(stamp(&std::fs::symlink_metadata(installed)?) == stamp(&b));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn full_blocks_partial_tail_and_same_size_edits() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let (pin, live) = (temp.path().join("pin"), temp.path().join("app"));
        let mut bytes = vec![42; BLOCK * 2 + 7];
        fs::write(&pin, &bytes)?;
        fs::write(&live, &bytes)?;
        compare(File::open(&pin)?, &live)?;
        for i in [0, BLOCK - 1, BLOCK, BLOCK + 1, bytes.len() - 1] {
            bytes[i] ^= 1;
            fs::write(&live, &bytes)?;
            assert!(compare(File::open(&pin)?, &live).is_err());
            bytes[i] ^= 1;
        }
        for len in [1, BLOCK, BLOCK + 1] {
            fs::write(&pin, &bytes[..len])?;
            fs::write(&live, &bytes[..len])?;
            compare(File::open(&pin)?, &live)?;
        }
        Ok(())
    }

    #[test]
    fn refuses_missing_redirected_aliased_empty_and_resized_files() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let (pin, live) = (temp.path().join("pin"), temp.path().join("app"));
        fs::write(&pin, b"abc")?;
        let refused = || compare(File::open(&pin).unwrap(), &live).is_err();
        assert!(refused());
        std::os::unix::fs::symlink(&pin, &live)?;
        assert!(refused());
        fs::remove_file(&live)?;
        fs::hard_link(&pin, &live)?;
        assert!(refused());
        fs::remove_file(&live)?;
        for data in ["ab", "abcd", ""] {
            fs::write(&live, data)?;
            assert!(refused());
        }
        fs::write(&pin, "")?;
        assert!(refused());
        Ok(())
    }
}
