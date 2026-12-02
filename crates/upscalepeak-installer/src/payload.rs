use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result, bail};

/// 8-byte trailer magic appended after the little-endian `u64` payload length.
pub const PAYLOAD_MAGIC: &[u8; 8] = b"UPSCPK01";

/// Trailer size in bytes: `[u64 payload_len][8-byte magic]`.
pub const TRAILER_LEN: u64 = 16;

/// Located offset and byte length of the embedded `tar.zst` payload inside a setup `.exe`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PayloadLocation {
    pub payload_offset: u64,
    pub payload_len: u64,
}

/// Summary returned after packing a staging directory into a self-extracting setup `.exe`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PayloadStats {
    pub base_pe_bytes: u64,
    pub payload_bytes: u64,
    pub files_packed: usize,
    pub total_bytes: u64,
}

/// Streaming progress update emitted during payload extraction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractProgress {
    pub files_done: usize,
    pub bytes_written: u64,
    pub compressed_bytes_read: u64,
    pub compressed_total_bytes: u64,
    pub current_file: String,
}

/// Summary returned after extracting the embedded payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtractStats {
    pub files_extracted: usize,
    pub bytes_written: u64,
}

/// Inspects `exe_path` for a trailing `[u64 payload_len][b"UPSCPK01"]` footer.
pub fn locate_payload_in_file(exe_path: &Path) -> Result<Option<PayloadLocation>> {
    let mut file = File::open(exe_path)
        .with_context(|| format!("failed to open executable '{}'", exe_path.display()))?;
    let total_len = file
        .metadata()
        .with_context(|| format!("failed to stat executable '{}'", exe_path.display()))?
        .len();

    if total_len < TRAILER_LEN {
        return Ok(None);
    }

    file.seek(SeekFrom::End(-(TRAILER_LEN as i64)))
        .context("failed to seek to payload trailer")?;
    let mut footer = [0u8; 16];
    file.read_exact(&mut footer)
        .context("failed to read 16-byte payload trailer")?;

    if &footer[8..16] != PAYLOAD_MAGIC {
        return Ok(None);
    }

    let payload_len = u64::from_le_bytes(footer[0..8].try_into().expect("8-byte length"));
    if payload_len == 0 || payload_len > total_len - TRAILER_LEN {
        bail!(
            "corrupted payload trailer in '{}': payload_len={payload_len}, file_len={total_len}",
            exe_path.display()
        );
    }

    let payload_offset = total_len - TRAILER_LEN - payload_len;
    Ok(Some(PayloadLocation {
        payload_offset,
        payload_len,
    }))
}

struct CountingWriter<W: Write> {
    inner: W,
    written: u64,
}

impl<W: Write> CountingWriter<W> {
    fn new(inner: W) -> Self {
        Self { inner, written: 0 }
    }
}

impl<W: Write> Write for CountingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.written += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

struct SharedCountingReader<R: Read> {
    inner: R,
    read_bytes: Arc<AtomicU64>,
}

impl<R: Read> Read for SharedCountingReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 {
            self.read_bytes.fetch_add(n as u64, Ordering::Relaxed);
        }
        Ok(n)
    }
}

fn collect_staging_files(root: &Path, current: &Path, out: &mut Vec<(PathBuf, String)>) -> Result<()> {
    let mut entries: Vec<_> = fs::read_dir(current)
        .with_context(|| format!("failed to read staging dir '{}'", current.display()))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .with_context(|| format!("failed to enumerate staging dir '{}'", current.display()))?;
    entries.sort_by_key(|e| e.file_name());

    for entry in entries {
        let abs = entry.path();
        let file_type = entry
            .file_type()
            .with_context(|| format!("failed to inspect '{}'", abs.display()))?;
        if file_type.is_dir() {
            collect_staging_files(root, &abs, out)?;
        } else if file_type.is_file() {
            let rel = abs
                .strip_prefix(root)
                .with_context(|| format!("failed to strip prefix from '{}'", abs.display()))?;
            let rel_posix = rel
                .components()
                .filter_map(|c| match c {
                    Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("/");
            if !rel_posix.is_empty() {
                out.push((abs, rel_posix));
            }
        }
    }
    Ok(())
}

/// Packs `base_exe` + zstd-compressed `staging_dir` + `[u64 len][b"UPSCPK01"]` into `output_exe`.
pub fn pack_directory_to_setup_exe(
    base_exe: &Path,
    staging_dir: &Path,
    output_exe: &Path,
) -> Result<PayloadStats> {
    if !staging_dir.is_dir() {
        bail!(
            "staging directory does not exist: '{}'",
            staging_dir.display()
        );
    }

    if let Some(parent) = output_exe.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create output dir '{}'", parent.display()))?;
        }
    }

    let base_prefix_len = match locate_payload_in_file(base_exe)? {
        Some(loc) => loc.payload_offset,
        None => fs::metadata(base_exe)
            .with_context(|| format!("failed to stat base exe '{}'", base_exe.display()))?
            .len(),
    };

    let mut files = Vec::new();
    collect_staging_files(staging_dir, staging_dir, &mut files)?;
    if files.is_empty() {
        bail!("staging directory '{}' contains no files", staging_dir.display());
    }

    let out_file = File::create(output_exe)
        .with_context(|| format!("failed to create output exe '{}'", output_exe.display()))?;
    let mut writer = BufWriter::new(out_file);

    // 1. Copy base PE executable bytes (without any pre-existing payload trailer).
    {
        let base_file = File::open(base_exe)
            .with_context(|| format!("failed to open base exe '{}'", base_exe.display()))?;
        let mut limited = BufReader::new(base_file).take(base_prefix_len);
        io::copy(&mut limited, &mut writer).context("failed to copy base PE executable")?;
    }

    // 2. Stream tar.zst (level 3) while counting compressed payload bytes.
    let mut counting_writer = CountingWriter::new(&mut writer);
    {
        let mut encoder = zstd::stream::write::Encoder::new(&mut counting_writer, 3)
            .context("failed to initialize zstd encoder")?;
        {
            let mut tar_builder = tar::Builder::new(&mut encoder);
            for (abs_path, rel_posix) in &files {
                tar_builder
                    .append_path_with_name(abs_path, rel_posix)
                    .with_context(|| format!("failed to pack '{}'", abs_path.display()))?;
            }
            tar_builder
                .finish()
                .context("failed to finalize tar archive")?;
        }
        encoder
            .finish()
            .context("failed to finalize zstd payload stream")?;
    }
    let payload_bytes = counting_writer.written;

    // 3. Write 16-byte trailer: [u64 little-endian payload_bytes][b"UPSCPK01"].
    writer
        .write_all(&payload_bytes.to_le_bytes())
        .context("failed to write payload length footer")?;
    writer
        .write_all(PAYLOAD_MAGIC)
        .context("failed to write payload magic footer")?;
    writer.flush().context("failed to flush setup executable")?;

    Ok(PayloadStats {
        base_pe_bytes: base_prefix_len,
        payload_bytes,
        files_packed: files.len(),
        total_bytes: base_prefix_len + payload_bytes + TRAILER_LEN,
    })
}

fn create_file_with_retry(dest_path: &Path) -> Result<File> {
    if let Ok(meta) = fs::metadata(dest_path) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            let _ = fs::set_permissions(dest_path, perms);
        }
    }

    let backoffs_ms = [50u64, 100, 200, 400, 800];
    let mut last_err: Option<io::Error> = None;

    for attempt in 0..=backoffs_ms.len() {
        match File::create(dest_path) {
            Ok(file) => return Ok(file),
            Err(err) => {
                let is_sharing_violation = err.raw_os_error() == Some(32);
                let is_transient =
                    err.kind() == io::ErrorKind::PermissionDenied || is_sharing_violation;
                if !is_transient || attempt == backoffs_ms.len() {
                    last_err = Some(err);
                    break;
                }
                last_err = Some(err);
                std::thread::sleep(std::time::Duration::from_millis(backoffs_ms[attempt]));
            }
        }
    }

    Err(last_err.expect("at least one error recorded")).with_context(|| {
        format!(
            "failed to create '{}' (file may be locked or access denied)",
            dest_path.display()
        )
    })
}

fn sanitize_archive_relative_path(raw: &Path) -> Result<PathBuf> {
    let mut clean = PathBuf::new();
    for component in raw.components() {
        match component {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                bail!("unsafe path component in archive entry: '{}'", raw.display());
            }
        }
    }
    if clean.as_os_str().is_empty() {
        bail!("empty path in archive entry");
    }
    Ok(clean)
}

/// Extracts the embedded `tar.zst` payload from `exe_path` into `target_dir`.
pub fn extract_payload_from_exe(
    exe_path: &Path,
    target_dir: &Path,
    progress_tx: Option<&flume::Sender<ExtractProgress>>,
) -> Result<ExtractStats> {
    let loc = locate_payload_in_file(exe_path)?.ok_or_else(|| {
        anyhow::anyhow!(
            "installer '{}' does not contain an embedded UPSCPK01 payload",
            exe_path.display()
        )
    })?;

    fs::create_dir_all(target_dir)
        .with_context(|| format!("failed to create install directory '{}'", target_dir.display()))?;

    let mut file = File::open(exe_path)
        .with_context(|| format!("failed to open setup executable '{}'", exe_path.display()))?;
    file.seek(SeekFrom::Start(loc.payload_offset))
        .context("failed to seek to embedded payload")?;

    let compressed_read = Arc::new(AtomicU64::new(0));
    let limited_reader = BufReader::new(file).take(loc.payload_len);
    let counting_reader = SharedCountingReader {
        inner: limited_reader,
        read_bytes: Arc::clone(&compressed_read),
    };
    let decoder = zstd::stream::read::Decoder::new(counting_reader)
        .context("failed to initialize zstd decoder")?;
    let mut archive = tar::Archive::new(decoder);

    let mut files_extracted = 0usize;
    let mut bytes_written = 0u64;

    for entry_res in archive.entries().context("failed to read tar entries")? {
        let mut entry = entry_res.context("failed to decode tar entry")?;
        let raw_path = entry.path().context("failed to read tar entry path")?.into_owned();
        let entry_type = entry.header().entry_type();

        if entry_type.is_dir() {
            if let Ok(rel) = sanitize_archive_relative_path(&raw_path) {
                fs::create_dir_all(target_dir.join(rel))?;
            }
            continue;
        }
        if !entry_type.is_file() {
            continue;
        }

        let rel_path = sanitize_archive_relative_path(&raw_path)?;
        let dest_path = target_dir.join(&rel_path);
        if let Some(parent) = dest_path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create '{}'", parent.display()))?;
        }

        let mut out_file = create_file_with_retry(&dest_path)?;
        let copied = io::copy(&mut entry, &mut out_file)
            .with_context(|| format!("failed to extract '{}'", dest_path.display()))?;
        out_file.flush()?;

        files_extracted += 1;
        bytes_written += copied;

        if let Some(tx) = progress_tx {
            let _ = tx.send(ExtractProgress {
                files_done: files_extracted,
                bytes_written,
                compressed_bytes_read: compressed_read.load(Ordering::Relaxed).min(loc.payload_len),
                compressed_total_bytes: loc.payload_len,
                current_file: rel_path.to_string_lossy().replace('\\', "/"),
            });
        }
    }

    Ok(ExtractStats {
        files_extracted,
        bytes_written,
    })
}

/// Copies only the installer PE prefix (stripping any embedded payload) to `dest_uninstaller`.
pub fn copy_pe_stub_as_uninstaller(source_exe: &Path, dest_uninstaller: &Path) -> Result<u64> {
    if let Some(parent) = dest_uninstaller.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create '{}'", parent.display()))?;
    }

    let copy_len = match locate_payload_in_file(source_exe)? {
        Some(loc) => loc.payload_offset,
        None => fs::metadata(source_exe)
            .with_context(|| format!("failed to stat '{}'", source_exe.display()))?
            .len(),
    };

    let src = File::open(source_exe)
        .with_context(|| format!("failed to open '{}'", source_exe.display()))?;
    let mut limited = BufReader::new(src).take(copy_len);
    let mut dst = BufWriter::new(create_file_with_retry(dest_uninstaller)?);
    let written = io::copy(&mut limited, &mut dst)
        .with_context(|| format!("failed to write uninstaller '{}'", dest_uninstaller.display()))?;
    dst.flush()?;
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "upscalepeak_installer_payload_{tag}_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_payload_pack_locate_extract_and_pe_stub_round_trip() {
        let root = temp_test_dir("roundtrip");
        let base_exe = root.join("base_installer.exe");
        let staging = root.join("staging");
        let setup_exe = root.join("UpscalePeak-Setup.exe");
        let target_dir = root.join("installed");
        let uninstaller_exe = target_dir.join("uninstall.exe");

        let dummy_pe = b"MZ\x90\x00DUMMY_PE_HEADER_AND_SECTIONS_0123456789ABCDEF";
        fs::write(&base_exe, dummy_pe).unwrap();
        assert_eq!(locate_payload_in_file(&base_exe).unwrap(), None);

        fs::create_dir_all(staging.join("bin")).unwrap();
        fs::create_dir_all(staging.join("models")).unwrap();
        fs::write(staging.join("upscalepeak.exe"), b"FAKE_UI_EXE").unwrap();
        fs::write(staging.join("bin").join("upscalepeak-bin.exe"), b"FAKE_NCNN_BIN").unwrap();
        fs::write(
            staging.join("models").join("animesharp-4x.bin"),
            vec![0x5Au8; 32 * 1024],
        )
        .unwrap();

        let pack_stats = pack_directory_to_setup_exe(&base_exe, &staging, &setup_exe).unwrap();
        assert_eq!(pack_stats.base_pe_bytes, dummy_pe.len() as u64);
        assert_eq!(pack_stats.files_packed, 3);
        assert!(pack_stats.payload_bytes > 0);

        let loc = locate_payload_in_file(&setup_exe).unwrap().unwrap();
        assert_eq!(loc.payload_offset, dummy_pe.len() as u64);
        assert_eq!(loc.payload_len, pack_stats.payload_bytes);

        let (tx, rx) = flume::unbounded();
        let extract_stats =
            extract_payload_from_exe(&setup_exe, &target_dir, Some(&tx)).unwrap();
        assert_eq!(extract_stats.files_extracted, 3);
        assert_eq!(
            fs::read(target_dir.join("upscalepeak.exe")).unwrap(),
            b"FAKE_UI_EXE"
        );
        assert_eq!(
            fs::read(target_dir.join("bin").join("upscalepeak-bin.exe")).unwrap(),
            b"FAKE_NCNN_BIN"
        );
        assert_eq!(
            fs::read(target_dir.join("models").join("animesharp-4x.bin")).unwrap(),
            vec![0x5Au8; 32 * 1024]
        );

        let events: Vec<_> = rx.try_iter().collect();
        assert_eq!(events.len(), 3);
        assert_eq!(events.last().unwrap().files_done, 3);

        let stub_len = copy_pe_stub_as_uninstaller(&setup_exe, &uninstaller_exe).unwrap();
        assert_eq!(stub_len, dummy_pe.len() as u64);
        assert_eq!(fs::read(&uninstaller_exe).unwrap(), dummy_pe);
        assert_eq!(locate_payload_in_file(&uninstaller_exe).unwrap(), None);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_corrupted_trailer_is_rejected() {
        let root = temp_test_dir("corrupt");
        let bad_exe = root.join("bad.exe");
        let mut bytes = vec![0u8; 64];
        bytes[48..56].copy_from_slice(&9999u64.to_le_bytes());
        bytes[56..64].copy_from_slice(PAYLOAD_MAGIC);
        fs::write(&bad_exe, bytes).unwrap();

        assert!(locate_payload_in_file(&bad_exe).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_overwrite_readonly_target_file_succeeds() {
        let root = temp_test_dir("readonly");
        let target = root.join("locked.bin");
        fs::write(&target, b"old").unwrap();
        let mut perms = fs::metadata(&target).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&target, perms).unwrap();

        {
            let mut f = create_file_with_retry(&target).unwrap();
            f.write_all(b"new_content").unwrap();
        }
        assert_eq!(fs::read(&target).unwrap(), b"new_content");
        let _ = fs::remove_dir_all(&root);
    }
}
