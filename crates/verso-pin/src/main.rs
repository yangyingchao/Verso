//! Trusted Kindle bootstrap tool. The launcher authenticates this tool before
//! invoking it and independently admits the returned SHA-256 against literals.
//! This process never executes an image or opens the application data folder.
use ring::digest::{Context, SHA256};
use std::fs::{self, File, Metadata, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::thread;
use std::time::Instant;

const BLOCK: usize = 256 * 1024;

fn require(ok: bool) -> io::Result<()> {
    if ok { Ok(()) } else { Err(io::Error::other("launch image changed or invalid")) }
}

fn unchanged(expected: &Metadata, current: Metadata) -> io::Result<()> {
    let stamp = |m: &Metadata| (m.dev(), m.ino(), m.len(), m.mtime(), m.mtime_nsec(), m.ctime(), m.ctime_nsec());
    require(current.is_file() && stamp(expected) == stamp(&current))
}

fn open(path: &Path) -> io::Result<File> {
    OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(path)
}

fn copy(source: &Path, private: &Path, initial: &Metadata) -> io::Result<File> {
    let mut input = open(source)?;
    unchanged(initial, input.metadata()?)?;
    #[cfg(target_os = "linux")]
    {
        use std::os::fd::AsRawFd;
        // SAFETY: the descriptor stays open for the call. This is only an I/O
        // hint. Unsupported advice cannot bypass any read or integrity check.
        unsafe { libc::posix_fadvise(input.as_raw_fd(), 0, 0, libc::POSIX_FADV_SEQUENTIAL) };
    }
    let mut output = OpenOptions::new().create_new(true).write(true).mode(0o600).open(private)?;
    let mut buf = vec![0; BLOCK];
    let mut remaining = initial.len();
    while remaining > 0 {
        let n = remaining.min(BLOCK as u64) as usize;
        input.read_exact(&mut buf[..n])?;
        output.write_all(&buf[..n])?;
        remaining -= n as u64;
    }
    require(input.read(&mut buf[..1])? == 0)?;
    unchanged(initial, input.metadata()?)?;
    output.set_permissions(Permissions::from_mode(0o500))?;
    let written = output.metadata()?;
    require(written.len() == initial.len() && written.nlink() == 1 && written.mode() & 0o777 == 0o500)?;
    drop(output);
    let sealed = open(private)?;
    unchanged(&written, sealed.metadata()?)?;
    Ok(sealed)
}

fn hash(mut sealed: &File, len: u64) -> io::Result<ring::digest::Digest> {
    let mut sha = Context::new(&SHA256);
    let mut buf = vec![0; BLOCK];
    let mut remaining = len;
    while remaining > 0 {
        let n = remaining.min(BLOCK as u64) as usize;
        sealed.read_exact(&mut buf[..n])?;
        sha.update(&buf[..n]);
        remaining -= n as u64;
    }
    require(sealed.read(&mut buf[..1])? == 0)?;
    Ok(sha.finish())
}

fn compare(sealed: &File, source: &Path, initial: &Metadata) -> io::Result<()> {
    let mut live = open(source)?;
    unchanged(initial, live.metadata()?)?;
    let (mut a, mut b) = (vec![0; BLOCK], vec![0; BLOCK]);
    let mut offset = 0;
    while offset < initial.len() {
        let n = (initial.len() - offset).min(BLOCK as u64) as usize;
        // Positioned reads leave the hash worker's file offset alone.
        sealed.read_exact_at(&mut a[..n], offset)?;
        live.read_exact(&mut b[..n])?;
        require(a[..n] == b[..n])?;
        offset += n as u64;
    }
    require(live.read(&mut b[..1])? == 0 && sealed.read_at(&mut a[..1], offset)? == 0)?;
    unchanged(initial, live.metadata()?)
}

fn executable(source: &Path) -> io::Result<Metadata> {
    let initial = fs::symlink_metadata(source)?;
    require(initial.is_file() && initial.len() != 0 && initial.mode() & 0o111 != 0)?;
    Ok(initial)
}

// A stamp can only reject an operation. Both inputs are read in full after
// Home returns, including when neither identity appears to have changed.
fn stamp(m: &Metadata) -> String {
    format!("{}:{}:{}:{}:{}:{}:{}", m.dev(), m.ino(), m.len(), m.mtime(), m.mtime_nsec(), m.ctime(), m.ctime_nsec())
}

fn prepare(source: &Path, private: &Path) -> io::Result<String> {
    let start = Instant::now();
    let initial = executable(source)?;
    let sealed = copy(source, private, &initial)?;
    unchanged(&initial, fs::symlink_metadata(source)?)?;
    let token = format!("{}:{}", stamp(&initial), stamp(&sealed.metadata()?));
    let _ = writeln!(io::stderr(), "launcher-prepare: copy_ms={}", start.elapsed().as_millis());
    Ok(token)
}

fn pin(source: &Path, private: &Path) -> io::Result<ring::digest::Digest> {
    verify(source, private, None)
}

fn verify(source: &Path, private: &Path, prepared: Option<&str>) -> io::Result<ring::digest::Digest> {
    let start = Instant::now();
    let initial = executable(source)?;
    let sealed = if let Some(token) = prepared {
        let file = open(private)?;
        let m = file.metadata()?;
        require(m.is_file() && m.nlink() == 1 && m.mode() & 0o777 == 0o500 && m.len() == initial.len())?;
        require((initial.dev(), initial.ino()) != (m.dev(), m.ino()))?;
        require(token == format!("{}:{}", stamp(&initial), stamp(&m)))?;
        file
    } else {
        copy(source, private, &initial)?
    };
    let copied = start.elapsed();
    let stamp = sealed.metadata()?;
    // Both readers start only after the last write, chmod and close. Nothing
    // can be admitted on a partial result, thread failure or failed comparison.
    let phase = Instant::now();
    let (digest, hash_time, compare_time) = thread::scope(|scope| -> io::Result<_> {
        let worker = thread::Builder::new().spawn_scoped(scope, || {
            let t = Instant::now();
            (hash(&sealed, initial.len()), t.elapsed())
        })?;
        let t = Instant::now();
        let matched = compare(&sealed, source, &initial);
        let compare_time = t.elapsed();
        let (digest, hash_time) = worker.join().map_err(|_| io::Error::other("hash worker failed"))?;
        matched?;
        Ok((digest?, hash_time, compare_time))
    })?;
    unchanged(&initial, fs::symlink_metadata(source)?)?;
    unchanged(&stamp, fs::symlink_metadata(private)?)?;
    let _ = writeln!(
        io::stderr(),
        "launcher-pin: copy_ms={} sha256_ms={} compare_ms={} parallel_ms={}",
        copied.as_millis(),
        hash_time.as_millis(),
        compare_time.as_millis(),
        phase.elapsed().as_millis()
    );
    Ok(digest)
}

fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let arg = args.next().ok_or_else(|| io::Error::other("missing installed image"))?;
    let source = Path::new(&arg);
    require(source.is_absolute() && source.file_name() == Some("verso-redesign".as_ref()))?;
    let private = Path::new("new");
    let mut out = io::stdout().lock();
    let digest = match args.next() {
        None => pin(source, private)?,
        Some(flag) if flag == "--prepare" && args.next().is_none() => {
            return writeln!(out, "{}", prepare(source, private)?);
        }
        Some(flag) if flag == "--finish" => {
            let token = args.next().ok_or_else(|| io::Error::other("missing preparation stamp"))?;
            require(args.next().is_none())?;
            verify(source, private, Some(token.to_str().unwrap_or_default()))?
        }
        _ => return Err(io::Error::other("invalid pin mode")),
    };
    for byte in digest.as_ref() {
        write!(out, "{byte:02x}")?;
    }
    writeln!(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn image(path: &Path, bytes: &[u8]) -> io::Result<()> {
        fs::write(path, bytes)?;
        fs::set_permissions(path, Permissions::from_mode(0o700))
    }

    #[test]
    fn prepared_image_needs_fresh_hash_and_full_comparison() -> io::Result<()> {
        let d = tempfile::tempdir()?;
        let (src, dst) = (d.path().join("app"), d.path().join("new"));
        image(&src, b"abc")?;
        let token = prepare(&src, &dst)?;
        assert!(prepare(&src, &dst).is_err());
        assert!(verify(&src, &dst, Some("untrusted")).is_err());
        assert_eq!(verify(&src, &dst, Some(&token))?.as_ref(), ring::digest::digest(&SHA256, b"abc").as_ref());
        fs::rename(&src, d.path().join("old"))?;
        image(&src, b"abc")?;
        assert!(verify(&src, &dst, Some(&token)).is_err());
        image(&src, b"xyz")?;
        // Even a matching pair of stamps never authenticates different bytes.
        let current = format!("{}:{}", stamp(&src.metadata()?), stamp(&dst.metadata()?));
        assert!(verify(&src, &dst, Some(&current)).is_err());
        Ok(())
    }

    #[test]
    fn prepared_private_replacement_and_redirect_are_rejected() -> io::Result<()> {
        let d = tempfile::tempdir()?;
        let (src, dst) = (d.path().join("app"), d.path().join("new"));
        image(&src, b"abc")?;
        let token = prepare(&src, &dst)?;
        fs::rename(&dst, d.path().join("old"))?;
        symlink(d.path().join("old"), &dst)?;
        assert!(verify(&src, &dst, Some(&token)).is_err());
        fs::remove_file(&dst)?;
        image(&dst, b"abc")?;
        fs::set_permissions(&dst, Permissions::from_mode(0o500))?;
        assert!(verify(&src, &dst, Some(&token)).is_err());
        Ok(())
    }

    #[test]
    fn sha256_known_answer_and_closed_private_copy() -> io::Result<()> {
        let d = tempfile::tempdir()?;
        let (src, dst) = (d.path().join("app"), d.path().join("new"));
        image(&src, b"abc")?;
        let hash = pin(&src, &dst)?;
        assert_eq!(format!("{hash:?}"), "SHA256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(fs::read(&dst)?, b"abc");
        assert_eq!(dst.metadata()?.mode() & 0o777, 0o500);
        assert!(pin(&src, &dst).is_err());
        Ok(())
    }

    #[test]
    fn full_partial_and_multiple_blocks() -> io::Result<()> {
        let d = tempfile::tempdir()?;
        let (src, dst) = (d.path().join("app"), d.path().join("new"));
        for len in [1, BLOCK - 1, BLOCK, BLOCK + 1, BLOCK * 5 + 11] {
            let bytes: Vec<_> = (0..len).map(|i| (i % 251) as u8).collect();
            image(&src, &bytes)?;
            let digest = pin(&src, &dst)?;
            assert_eq!(digest.as_ref(), ring::digest::digest(&SHA256, &bytes).as_ref());
            assert_eq!(fs::read(&dst)?, bytes);
            fs::remove_file(&dst)?;
        }
        Ok(())
    }

    #[test]
    fn comparison_rejects_same_size_edits_short_reads_and_trailing_bytes() -> io::Result<()> {
        let d = tempfile::tempdir()?;
        let (src, dst) = (d.path().join("app"), d.path().join("new"));
        let bytes = vec![17; BLOCK * 2 + 3];
        image(&src, &bytes)?;
        let initial = src.metadata()?;
        for pos in [0, BLOCK - 1, BLOCK, bytes.len() - 1] {
            let mut different = bytes.clone();
            different[pos] ^= 1;
            fs::write(&dst, different)?;
            assert!(compare(&open(&dst)?, &src, &initial).is_err());
        }
        for len in [bytes.len() - 1, bytes.len() + 1] {
            fs::write(&dst, vec![17; len])?;
            assert!(compare(&open(&dst)?, &src, &initial).is_err());
            assert!(hash(&open(&dst)?, initial.len()).is_err());
        }
        Ok(())
    }

    #[test]
    fn rejects_replacement_even_if_bytes_match() -> io::Result<()> {
        let d = tempfile::tempdir()?;
        let (src, dst) = (d.path().join("app"), d.path().join("new"));
        image(&src, b"same")?;
        let initial = src.metadata()?;
        let sealed = copy(&src, &dst, &initial)?;
        fs::rename(&src, d.path().join("old"))?;
        image(&src, b"same")?;
        assert!(compare(&sealed, &src, &initial).is_err());
        Ok(())
    }

    #[test]
    fn refuses_redirects_non_executables_empty_and_occupied_paths() -> io::Result<()> {
        let d = tempfile::tempdir()?;
        let (src, dst) = (d.path().join("app"), d.path().join("new"));
        assert!(pin(&src, &dst).is_err());
        image(&src, b"")?;
        assert!(pin(&src, &dst).is_err());
        image(&src, b"keep")?;
        fs::set_permissions(&src, Permissions::from_mode(0o600))?;
        assert!(pin(&src, &dst).is_err());
        image(&src, b"keep")?;
        symlink(&src, d.path().join("alias"))?;
        assert!(pin(&d.path().join("alias"), &dst).is_err());
        symlink(&src, &dst)?;
        assert!(pin(&src, &dst).is_err());
        assert_eq!(fs::read(&src)?, b"keep");
        Ok(())
    }
}
