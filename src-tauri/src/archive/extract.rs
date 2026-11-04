// SPDX-License-Identifier: GPL-3.0-or-later
// License: GNU GPLv3 or later. See the license file in the project root for more information.
// Copyright © 2021 - present Aleksey Hoffman. All rights reserved.

use std::fs;
use std::io::{Read, Seek, Write};
use std::path::{Component, Path, PathBuf};
use zip::result::ZipError;
use zip::ZipArchive;

use super::encoding::decode_zip_entry_path_str;
use super::format::ArchiveFormat;
use super::jobs::{
    ProgressSink, ARCHIVE_ERROR_OUTPUT_ALREADY_EXISTS, ARCHIVE_ERROR_WRONG_PASSWORD,
    ARCHIVE_JOB_CANCELLED,
};

const IO_COPY_CHUNK_BYTES: usize = 256 * 1024;

pub fn is_safe_archive_relative_path(path: &Path) -> bool {
    path.components()
        .all(|component| matches!(component, Component::Normal(_) | Component::CurDir))
}

pub fn normalize_archive_relative_path(path: &Path) -> PathBuf {
    path.components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part),
            _ => None,
        })
        .collect()
}

pub fn find_common_single_root_dir<'a, I>(entries: I) -> Option<PathBuf>
where
    I: IntoIterator<Item = (&'a Path, bool)>,
{
    let mut common_root: Option<PathBuf> = None;
    let mut has_nested_entry = false;

    for (path, is_dir) in entries {
        let normalized = normalize_archive_relative_path(path);
        let mut components = normalized.components();
        let Some(first) = components.next() else {
            continue;
        };
        let first_path = PathBuf::from(first.as_os_str());
        let has_more = components.next().is_some();

        if !has_more && !is_dir {
            return None;
        }
        if has_more {
            has_nested_entry = true;
        }

        match &common_root {
            None => common_root = Some(first_path),
            Some(existing) if existing != &first_path => return None,
            Some(_) => {}
        }
    }

    if has_nested_entry {
        common_root
    } else {
        None
    }
}

fn is_zip_password_incorrect(error: &ZipError) -> bool {
    matches!(error, ZipError::InvalidPassword)
}

fn is_zip_password_required(error: &ZipError) -> bool {
    matches!(
        error,
        ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED)
    )
}

#[derive(Clone)]
pub struct ProgressCounter(std::sync::Arc<std::sync::atomic::AtomicU64>);

impl ProgressCounter {
    pub fn new() -> (Self, Self) {
        let counter = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        (ProgressCounter(counter.clone()), ProgressCounter(counter))
    }
    pub fn get(&self) -> u64 {
        self.0.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub fn add(&self, bytes: u64) {
        self.0.fetch_add(bytes, std::sync::atomic::Ordering::Relaxed);
    }
}

pub struct CountingReader<R> {
    inner: R,
    counter: ProgressCounter,
}

impl<R: Read> CountingReader<R> {
    pub fn new(inner: R, counter: ProgressCounter) -> Self {
        Self { inner, counter }
    }
}

impl<R: Read> Read for CountingReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.counter.add(n as u64);
        Ok(n)
    }
}

pub fn copy_with_periodic_cancel<R: Read + ?Sized, W: Write + ?Sized>(
    reader: &mut R,
    writer: &mut W,
    sink: Option<&ProgressSink>,
) -> Result<(), String> {
    let mut buffer = vec![0u8; IO_COPY_CHUNK_BYTES];
    loop {
        if let Some(progress_sink) = sink {
            progress_sink.check_cancelled()?;
        }
        let read_count = reader
            .read(&mut buffer)
            .map_err(|error| format!("Failed to read data: {}", error))?;
        if read_count == 0 {
            break;
        }
        writer
            .write_all(&buffer[..read_count])
            .map_err(|error| format!("Failed to write data: {}", error))?;
    }
    Ok(())
}

pub fn get_entry_path<R: Read + ?Sized>(
    file: &zip::read::ZipFile<'_, R>,
    encoding: Option<&str>,
) -> Result<PathBuf, String> {
    if let Some(enc_label) = encoding {
        let path = PathBuf::from(decode_zip_entry_path_str(file.name_raw(), enc_label)?);

        if !is_safe_archive_relative_path(&path) {
            return Err("Zip contains unsafe path entry".to_string());
        }

        Ok(path)
    } else {
        file.enclosed_name()
            .ok_or_else(|| "Zip contains unsafe path entry".to_string())
            .map(|path| path.to_path_buf())
    }
}

fn extract_entry_name<R: Read + ?Sized>(
    file: &zip::read::ZipFile<'_, R>,
    encoding: Option<&str>,
) -> String {
    get_entry_path(file, encoding)
        .map(|path| path.display().to_string())
        .unwrap_or_else(|_| file.name().to_string())
}

fn read_entry<'a, R: Read + Seek>(
    archive: &'a mut ZipArchive<R>,
    index: usize,
    password: Option<&[u8]>,
) -> Result<zip::read::ZipFile<'a, R>, String> {
    match password {
        Some(password_bytes) => archive
            .by_index_decrypt(index, password_bytes)
            .map_err(|error| {
                if is_zip_password_incorrect(&error) || is_zip_password_required(&error) {
                    ARCHIVE_ERROR_WRONG_PASSWORD.to_string()
                } else {
                    format!("Failed to read zip entry: {}", error)
                }
            }),
        None => archive
            .by_index(index)
            .map_err(|error| format!("Failed to read zip entry: {}", error)),
    }
}

#[allow(dead_code)]
pub fn extract_zip_to_directory(
    zip_path: &Path,
    dest_dir: &Path,
    password: Option<&[u8]>,
    encoding: Option<&str>,
) -> Result<(), String> {
    extract_zip_to_directory_with_sink(zip_path, dest_dir, password, encoding, None)
}

pub fn extract_zip_to_directory_stripping_common_root(
    zip_path: &Path,
    dest_dir: &Path,
) -> Result<(), String> {
    extract_zip_to_directory_internal(zip_path, dest_dir, None, None, None, true)
}

pub fn extract_zip_to_directory_with_sink(
    zip_path: &Path,
    dest_dir: &Path,
    password: Option<&[u8]>,
    encoding: Option<&str>,
    sink: Option<&ProgressSink>,
) -> Result<(), String> {
    extract_zip_to_directory_internal(zip_path, dest_dir, password, encoding, sink, false)
}

fn extract_zip_to_directory_internal(
    zip_path: &Path,
    dest_dir: &Path,
    password: Option<&[u8]>,
    encoding: Option<&str>,
    sink: Option<&ProgressSink>,
    strip_common_root: bool,
) -> Result<(), String> {
    fs::create_dir_all(dest_dir)
        .map_err(|error| format!("Failed to create destination: {}", error))?;
    let canonical_dest_dir = dest_dir
        .canonicalize()
        .map_err(|error| format!("Failed to resolve destination: {}", error))?;
    let file =
        fs::File::open(zip_path).map_err(|error| format!("Failed to open zip file: {}", error))?;

    let mut archive =
        ZipArchive::new(file).map_err(|error| format!("Failed to read zip archive: {}", error))?;

    let total_entries = archive.len().max(1) as u32;
    let root_dir: Option<PathBuf> = if strip_common_root {
        let mut entry_meta = Vec::with_capacity(archive.len());
        for archive_index in 0..archive.len() {
            if let Some(progress_sink) = sink {
                progress_sink.check_cancelled()?;
            }
            let file = read_entry(&mut archive, archive_index, password)?;
            let enclosed_path = get_entry_path(&file, encoding)?;
            entry_meta.push((enclosed_path, file.is_dir()));
        }
        find_common_single_root_dir(
            entry_meta
                .iter()
                .map(|(path, is_dir)| (path.as_path(), *is_dir)),
        )
    } else {
        None
    };

    for archive_index in 0..archive.len() {
        if let Some(progress_sink) = sink {
            progress_sink.check_cancelled()?;
        }

        let mut file = read_entry(&mut archive, archive_index, password)?;

        if let Some(progress_sink) = sink {
            let percent = ((archive_index as u32 + 1) * 100 / total_entries).min(100);
            let detail = extract_entry_name(&file, encoding);
            progress_sink.report(percent, detail);
        }

        let enclosed_path = normalize_archive_relative_path(&get_entry_path(&file, encoding)?);

        let relative_path = if let Some(root) = &root_dir {
            enclosed_path
                .strip_prefix(root)
                .unwrap_or(&enclosed_path)
                .to_path_buf()
        } else {
            enclosed_path
        };

        if relative_path.as_os_str().is_empty() {
            continue;
        }

        let outpath = dest_dir.join(&relative_path);

        if !outpath.starts_with(dest_dir) {
            return Err("Zip extraction blocked due to unsafe output path".to_string());
        }

        if file.is_dir() {
            if outpath.exists() {
                let metadata = fs::symlink_metadata(&outpath)
                    .map_err(|error| format!("Failed to inspect output path: {}", error))?;
                if !metadata.is_dir() {
                    return Err(ARCHIVE_ERROR_OUTPUT_ALREADY_EXISTS.to_string());
                }
            } else {
                fs::create_dir_all(&outpath)
                    .map_err(|error| format!("Failed to create directory: {}", error))?;
            }

            let resolved_output = outpath
                .canonicalize()
                .map_err(|error| format!("Failed to resolve output path: {}", error))?;
            if !resolved_output.starts_with(&canonical_dest_dir) {
                return Err("Zip extraction blocked due to unsafe output path".to_string());
            }
        } else {
            if let Some(parent) = outpath.parent() {
                if !parent.exists() {
                    fs::create_dir_all(parent)
                        .map_err(|error| format!("Failed to create parent directory: {}", error))?;
                }

                let resolved_parent = parent
                    .canonicalize()
                    .map_err(|error| format!("Failed to resolve output directory: {}", error))?;
                if !resolved_parent.starts_with(&canonical_dest_dir) {
                    return Err("Zip extraction blocked due to unsafe output path".to_string());
                }
            }

            if outpath.exists() {
                return Err(ARCHIVE_ERROR_OUTPUT_ALREADY_EXISTS.to_string());
            }

            let entry_unix_mode = file.unix_mode();
            let entry_is_encrypted = file.encrypted();
            let mut outfile = fs::File::create(&outpath)
                .map_err(|error| format!("Failed to create file: {}", error))?;

            match copy_with_periodic_cancel(&mut file, &mut outfile, sink) {
                Ok(()) => {}
                Err(message) => {
                    if message == ARCHIVE_JOB_CANCELLED {
                        let _ = fs::remove_file(&outpath);
                    } else if password.is_some() && entry_is_encrypted {
                        let _ = fs::remove_file(&outpath);
                        return Err(ARCHIVE_ERROR_WRONG_PASSWORD.to_string());
                    }
                    return Err(message);
                }
            }

            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if let Some(mode) = entry_unix_mode {
                    fs::set_permissions(&outpath, fs::Permissions::from_mode(mode))
                        .map_err(|error| format!("Failed to set file permissions: {}", error))?;
                }
            }
            #[cfg(not(unix))]
            let _ = entry_unix_mode;
        }
    }

    Ok(())
}

pub fn extract_tar_to_directory_with_sink<R: Read>(
    reader: R,
    dest_dir: &Path,
    total_bytes: Option<u64>,
    sink: Option<&ProgressSink>,
) -> Result<(), String> {
    fs::create_dir_all(dest_dir)
        .map_err(|error| format!("Failed to create destination: {}", error))?;
    let canonical_dest_dir = dest_dir
        .canonicalize()
        .map_err(|error| format!("Failed to resolve destination: {}", error))?;

    let (counter_reader, counter_loop) = ProgressCounter::new();
    let mut counting_reader = CountingReader::new(reader, counter_reader);
    let mut archive = tar::Archive::new(&mut counting_reader);

    let entries = archive
        .entries()
        .map_err(|error| format!("Failed to read tar entries: {}", error))?;

    for entry_result in entries {
        if let Some(progress_sink) = sink {
            progress_sink.check_cancelled()?;
        }

        let mut entry =
            entry_result.map_err(|error| format!("Failed to read tar entry: {}", error))?;
        let entry_path = entry
            .path()
            .map_err(|error| format!("Failed to read tar entry path: {}", error))?
            .to_path_buf();

        if !is_safe_archive_relative_path(&entry_path) {
            return Err("Tar contains unsafe path entry".to_string());
        }

        if let Some(progress_sink) = sink {
            let percent = if let Some(total) = total_bytes {
                if total > 0 {
                    ((counter_loop.get() * 100) / total).min(100) as u32
                } else {
                    100
                }
            } else {
                50
            };
            progress_sink.report(percent, entry_path.display().to_string());
        }

        let relative_path = normalize_archive_relative_path(&entry_path);

        if relative_path.as_os_str().is_empty() {
            continue;
        }

        let outpath = dest_dir.join(&relative_path);
        if !outpath.starts_with(dest_dir) {
            return Err("Tar extraction blocked due to unsafe output path".to_string());
        }

        let entry_type = entry.header().entry_type();
        if entry_type.is_dir() {
            if outpath.exists() {
                let metadata = fs::symlink_metadata(&outpath)
                    .map_err(|error| format!("Failed to inspect output path: {}", error))?;
                if !metadata.is_dir() {
                    return Err(ARCHIVE_ERROR_OUTPUT_ALREADY_EXISTS.to_string());
                }
            } else {
                fs::create_dir_all(&outpath)
                    .map_err(|error| format!("Failed to create directory: {}", error))?;
            }

            let resolved_output = outpath
                .canonicalize()
                .map_err(|error| format!("Failed to resolve output path: {}", error))?;
            if !resolved_output.starts_with(&canonical_dest_dir) {
                return Err("Tar extraction blocked due to unsafe output path".to_string());
            }
        } else if entry_type.is_file() {
            if let Some(parent) = outpath.parent() {
                if !parent.exists() {
                    fs::create_dir_all(parent)
                        .map_err(|error| format!("Failed to create parent directory: {}", error))?;
                }
                let resolved_parent = parent
                    .canonicalize()
                    .map_err(|error| format!("Failed to resolve output directory: {}", error))?;
                if !resolved_parent.starts_with(&canonical_dest_dir) {
                    return Err("Tar extraction blocked due to unsafe output path".to_string());
                }
            }

            if outpath.exists() {
                return Err(ARCHIVE_ERROR_OUTPUT_ALREADY_EXISTS.to_string());
            }

            let entry_mode = entry.header().mode().ok();
            let mut outfile = fs::File::create(&outpath)
                .map_err(|error| format!("Failed to create file: {}", error))?;

            match copy_with_periodic_cancel(&mut entry, &mut outfile, sink) {
                Ok(()) => {}
                Err(message) => {
                    if message == ARCHIVE_JOB_CANCELLED {
                        let _ = fs::remove_file(&outpath);
                    }
                    return Err(message);
                }
            }

            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if let Some(mode) = entry_mode {
                    let _ = fs::set_permissions(&outpath, fs::Permissions::from_mode(mode));
                }
            }
            #[cfg(not(unix))]
            let _ = entry_mode;
        }
    }

    Ok(())
}

pub fn extract_sevenz_to_directory_with_sink(
    archive_path: &Path,
    dest_dir: &Path,
    password: Option<&[u8]>,
    sink: Option<&ProgressSink>,
) -> Result<(), String> {
    fs::create_dir_all(dest_dir)
        .map_err(|error| format!("Failed to create destination: {}", error))?;
    let canonical_dest_dir = dest_dir
        .canonicalize()
        .map_err(|error| format!("Failed to resolve destination: {}", error))?;

    let file = fs::File::open(archive_path)
        .map_err(|error| format!("Failed to open 7z file: {}", error))?;
    let len = file
        .metadata()
        .map_err(|error| format!("Failed to inspect 7z file: {}", error))?
        .len();

    let pwd = password
        .and_then(|p| std::str::from_utf8(p).ok())
        .map(sevenz_rust::Password::from)
        .unwrap_or_else(sevenz_rust::Password::empty);

    let mut seven = sevenz_rust::SevenZReader::new(file, len, pwd).map_err(|error| {
        if matches!(
            error,
            sevenz_rust::Error::PasswordRequired | sevenz_rust::Error::MaybeBadPassword(_)
        ) {
            ARCHIVE_ERROR_WRONG_PASSWORD.to_string()
        } else {
            format!("Failed to read 7z archive: {}", error)
        }
    })?;

    let total_entries = seven.archive().files.len().max(1) as u32;

    let mut entry_index = 0u32;
    seven
        .for_each_entries(|entry, reader| {
            if let Some(progress_sink) = sink {
                if let Err(msg) = progress_sink.check_cancelled() {
                    return Err(sevenz_rust::Error::other(msg));
                }
                let percent = ((entry_index + 1) * 100 / total_entries).min(100);
                progress_sink.report(percent, entry.name().to_string());
            }
            entry_index += 1;

            let enclosed_path = PathBuf::from(entry.name().replace('\\', "/"));
            if !is_safe_archive_relative_path(&enclosed_path) {
                return Err(sevenz_rust::Error::other(
                    "7z contains unsafe path entry",
                ));
            }

            let relative_path = normalize_archive_relative_path(&enclosed_path);

            if relative_path.as_os_str().is_empty() {
                return Ok(true);
            }

            let outpath = dest_dir.join(&relative_path);
            if !outpath.starts_with(dest_dir) {
                return Err(sevenz_rust::Error::other(
                    "7z extraction blocked due to unsafe output path",
                ));
            }

            if entry.is_directory() {
                if outpath.exists() {
                    let metadata = fs::symlink_metadata(&outpath)
                        .map_err(|e| sevenz_rust::Error::io(e))?;
                    if !metadata.is_dir() {
                        return Err(sevenz_rust::Error::other(
                            ARCHIVE_ERROR_OUTPUT_ALREADY_EXISTS,
                        ));
                    }
                } else {
                    fs::create_dir_all(&outpath).map_err(|e| sevenz_rust::Error::io(e))?;
                }

                let resolved = outpath
                    .canonicalize()
                    .map_err(|e| sevenz_rust::Error::io(e))?;
                if !resolved.starts_with(&canonical_dest_dir) {
                    return Err(sevenz_rust::Error::other(
                        "7z extraction blocked due to unsafe output path",
                    ));
                }
            } else {
                if let Some(parent) = outpath.parent() {
                    if !parent.exists() {
                        fs::create_dir_all(parent).map_err(|e| sevenz_rust::Error::io(e))?;
                    }
                    let resolved_parent = parent
                        .canonicalize()
                        .map_err(|e| sevenz_rust::Error::io(e))?;
                    if !resolved_parent.starts_with(&canonical_dest_dir) {
                        return Err(sevenz_rust::Error::other(
                            "7z extraction blocked due to unsafe output path",
                        ));
                    }
                }

                if outpath.exists() {
                    return Err(sevenz_rust::Error::other(
                        ARCHIVE_ERROR_OUTPUT_ALREADY_EXISTS,
                    ));
                }

                let mut outfile =
                    fs::File::create(&outpath).map_err(|e| sevenz_rust::Error::io(e))?;
                if let Err(msg) = copy_with_periodic_cancel(reader, &mut outfile, sink) {
                    if msg == ARCHIVE_JOB_CANCELLED {
                        let _ = fs::remove_file(&outpath);
                    }
                    return Err(sevenz_rust::Error::other(msg));
                }
            }

            Ok(true)
        })
        .map_err(|e| e.to_string())?;

    Ok(())
}

#[allow(dead_code)]
pub fn extract_archive_to_directory(
    archive_path: &Path,
    dest_dir: &Path,
    password: Option<&[u8]>,
    encoding: Option<&str>,
) -> Result<(), String> {
    extract_archive_to_directory_with_sink(archive_path, dest_dir, password, encoding, None)
}

pub fn extract_archive_to_directory_with_sink(
    archive_path: &Path,
    dest_dir: &Path,
    password: Option<&[u8]>,
    encoding: Option<&str>,
    sink: Option<&ProgressSink>,
) -> Result<(), String> {
    let format = ArchiveFormat::from_path(archive_path)
        .ok_or_else(|| "Unsupported archive format".to_string())?;

    match format {
        ArchiveFormat::Zip => {
            extract_zip_to_directory_with_sink(archive_path, dest_dir, password, encoding, sink)
        }
        ArchiveFormat::Tar => {
            let file = fs::File::open(archive_path)
                .map_err(|e| format!("Failed to open tar file: {}", e))?;
            let len = file.metadata().ok().map(|m| m.len());
            extract_tar_to_directory_with_sink(file, dest_dir, len, sink)
        }
        ArchiveFormat::TarGz => {
            let file = fs::File::open(archive_path)
                .map_err(|e| format!("Failed to open tar.gz file: {}", e))?;
            let len = file.metadata().ok().map(|m| m.len());
            let decoder = flate2::read::GzDecoder::new(file);
            extract_tar_to_directory_with_sink(decoder, dest_dir, len, sink)
        }
        ArchiveFormat::TarXz => {
            let file = fs::File::open(archive_path)
                .map_err(|e| format!("Failed to open tar.xz file: {}", e))?;
            let len = file.metadata().ok().map(|m| m.len());
            let decoder = xz2::read::XzDecoder::new(file);
            extract_tar_to_directory_with_sink(decoder, dest_dir, len, sink)
        }
        ArchiveFormat::TarBz2 => {
            let file = fs::File::open(archive_path)
                .map_err(|e| format!("Failed to open tar.bz2 file: {}", e))?;
            let len = file.metadata().ok().map(|m| m.len());
            let decoder = bzip2::read::BzDecoder::new(file);
            extract_tar_to_directory_with_sink(decoder, dest_dir, len, sink)
        }
        ArchiveFormat::SevenZip => {
            extract_sevenz_to_directory_with_sink(archive_path, dest_dir, password, sink)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::unstable::write::FileOptionsExt;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn zip_file_options() -> SimpleFileOptions {
        SimpleFileOptions::default()
    }

    #[test]
    fn rejects_zip_slip_path_components() {
        assert!(!is_safe_archive_relative_path(Path::new("../etc/passwd")));
        assert!(!is_safe_archive_relative_path(Path::new("a/../b")));
    }

    #[test]
    fn accepts_simple_relative_paths() {
        assert!(is_safe_archive_relative_path(Path::new("a/b")));
        assert!(is_safe_archive_relative_path(Path::new("./a")));
    }

    #[test]
    fn round_trip_zip_create_and_extract() {
        let temp = tempfile::tempdir().unwrap();
        let source_file = temp.path().join("hello.txt");
        fs::write(&source_file, b"content").unwrap();

        let zip_path = temp.path().join("out.zip");
        super::super::compress::create_archive_from_sources_with_sink(
            std::slice::from_ref(&source_file),
            &zip_path,
            None,
        )
        .unwrap();

        let extract_dir = temp.path().join("extracted");
        fs::create_dir_all(&extract_dir).unwrap();
        extract_archive_to_directory(&zip_path, &extract_dir, None, None).unwrap();

        let extracted = extract_dir.join("hello.txt");
        assert_eq!(fs::read(&extracted).unwrap(), b"content");
    }

    #[test]
    fn round_trip_tar_gz_extract() {
        let temp = tempfile::tempdir().unwrap();
        let source_file = temp.path().join("tar_hello.txt");
        fs::write(&source_file, b"tar content").unwrap();

        let archive_path = temp.path().join("out.tar.gz");
        super::super::compress::create_archive_from_sources_with_sink(
            std::slice::from_ref(&source_file),
            &archive_path,
            None,
        )
        .unwrap();

        let extract_dir = temp.path().join("extracted_tar");
        fs::create_dir_all(&extract_dir).unwrap();
        extract_archive_to_directory(&archive_path, &extract_dir, None, None).unwrap();

        let extracted = extract_dir.join("tar_hello.txt");
        assert_eq!(fs::read(&extracted).unwrap(), b"tar content");
    }

    #[test]
    fn round_trip_7z_extract() {
        let temp = tempfile::tempdir().unwrap();
        let source_file = temp.path().join("7z_hello.txt");
        fs::write(&source_file, b"7z content").unwrap();

        let archive_path = temp.path().join("out.7z");
        super::super::compress::create_archive_from_sources_with_sink(
            std::slice::from_ref(&source_file),
            &archive_path,
            None,
        )
        .unwrap();

        let extract_dir = temp.path().join("extracted_7z");
        fs::create_dir_all(&extract_dir).unwrap();
        extract_archive_to_directory(&archive_path, &extract_dir, None, None).unwrap();

        let extracted = extract_dir.join("7z_hello.txt");
        assert_eq!(fs::read(&extracted).unwrap(), b"7z content");
    }

    #[test]
    fn malicious_zip_does_not_escape() {
        let temp = tempfile::tempdir().unwrap();
        let zip_path = temp.path().join("evil.zip");
        let mut zip_writer = ZipWriter::new(fs::File::create(&zip_path).unwrap());
        let options = zip_file_options();
        zip_writer.start_file("../escape.txt", options).unwrap();
        zip_writer.write_all(b"x").unwrap();
        zip_writer.finish().unwrap();

        let extract_dir = temp.path().join("safe");
        fs::create_dir_all(&extract_dir).unwrap();
        let result = extract_archive_to_directory(&zip_path, &extract_dir, None, None);
        assert!(result.is_err());
    }

    #[test]
    fn extraction_rejects_existing_output_file() {
        let temp = tempfile::tempdir().unwrap();
        let zip_path = temp.path().join("archive.zip");
        let mut zip_writer = ZipWriter::new(fs::File::create(&zip_path).unwrap());
        let options = zip_file_options();
        zip_writer.start_file("hello.txt", options).unwrap();
        zip_writer.write_all(b"new").unwrap();
        zip_writer.finish().unwrap();

        let extract_dir = temp.path().join("extract");
        fs::create_dir_all(&extract_dir).unwrap();
        fs::write(extract_dir.join("hello.txt"), b"existing").unwrap();

        let result = extract_archive_to_directory(&zip_path, &extract_dir, None, None);
        assert_eq!(result.unwrap_err(), ARCHIVE_ERROR_OUTPUT_ALREADY_EXISTS);
    }

    #[test]
    fn extract_encrypted_zip_rejects_wrong_password() {
        let temp = tempfile::tempdir().unwrap();
        let zip_path = temp.path().join("encrypted.zip");
        let mut zip_writer = ZipWriter::new(fs::File::create(&zip_path).unwrap());
        let options = zip_file_options()
            .with_deprecated_encryption(b"aaaaaa")
            .unwrap();
        zip_writer.start_file("secret.txt", options).unwrap();
        zip_writer.write_all(b"hidden").unwrap();
        zip_writer.finish().unwrap();

        let extract_dir = temp.path().join("extracted");
        fs::create_dir_all(&extract_dir).unwrap();
        let result = extract_archive_to_directory(&zip_path, &extract_dir, Some(b"wrong"), None);
        assert_eq!(result.unwrap_err(), ARCHIVE_ERROR_WRONG_PASSWORD);
    }

    #[test]
    fn preserves_nested_folder_hierarchy_across_all_formats() {
        let temp = tempfile::tempdir().unwrap();
        let source_root = temp.path().join("source");
        let project_dir = source_root.join("project");
        let src_dir = project_dir.join("src").join("nested");
        let empty_dir = project_dir.join("empty_dir");
        let sibling_dir = source_root.join("docs");
        let root_file = source_root.join("README.md");

        fs::create_dir_all(&src_dir).unwrap();
        fs::create_dir_all(&empty_dir).unwrap();
        fs::create_dir_all(&sibling_dir).unwrap();
        fs::write(&root_file, b"root readme").unwrap();
        fs::write(project_dir.join("Cargo.toml"), b"[package]").unwrap();
        fs::write(src_dir.join("main.rs"), b"fn main() {}").unwrap();
        fs::write(sibling_dir.join("guide.txt"), b"guide").unwrap();

        let sources = vec![project_dir, sibling_dir, root_file];

        for ext in ["zip", "tar", "tar.gz", "tar.xz", "tar.bz2", "7z"] {
            let archive_path = temp.path().join(format!("bundle.{}", ext));
            super::super::compress::create_archive_from_sources_with_sink(
                &sources,
                &archive_path,
                None,
            )
            .unwrap();

            let extract_dir = temp.path().join(format!("extracted_{}", ext));
            fs::create_dir_all(&extract_dir).unwrap();
            extract_archive_to_directory(&archive_path, &extract_dir, None, None).unwrap();

            assert_eq!(
                fs::read(extract_dir.join("README.md")).unwrap(),
                b"root readme",
                "failed root file for {}",
                ext
            );
            assert_eq!(
                fs::read(extract_dir.join("project/Cargo.toml")).unwrap(),
                b"[package]",
                "failed project/Cargo.toml for {}",
                ext
            );
            assert_eq!(
                fs::read(extract_dir.join("project/src/nested/main.rs")).unwrap(),
                b"fn main() {}",
                "failed project/src/nested/main.rs for {}",
                ext
            );
            assert!(
                extract_dir.join("project/empty_dir").is_dir(),
                "failed empty_dir for {}",
                ext
            );
            assert_eq!(
                fs::read(extract_dir.join("docs/guide.txt")).unwrap(),
                b"guide",
                "failed docs/guide.txt for {}",
                ext
            );
        }
    }

    #[test]
    fn common_single_root_stripping_only_strips_when_all_entries_share_root() {
        let temp = tempfile::tempdir().unwrap();

        // 1. Single common root folder ("repo-1.0.0/...") -> stripped
        let wrapped_zip = temp.path().join("wrapped.zip");
        {
            let mut writer = ZipWriter::new(fs::File::create(&wrapped_zip).unwrap());
            let opts = zip_file_options();
            writer.add_directory("repo-1.0.0/", opts).unwrap();
            writer
                .start_file("repo-1.0.0/manifest.json", opts)
                .unwrap();
            writer.write_all(b"{}").unwrap();
            writer
                .start_file("repo-1.0.0/src/index.js", opts)
                .unwrap();
            writer.write_all(b"export default {}").unwrap();
            writer.finish().unwrap();
        }
        let out_wrapped = temp.path().join("out_wrapped");
        extract_zip_to_directory_stripping_common_root(&wrapped_zip, &out_wrapped).unwrap();
        assert!(out_wrapped.join("manifest.json").is_file());
        assert!(out_wrapped.join("src/index.js").is_file());

        // 2. Root file + subfolder ("ffmpeg" + "doc/manual.txt") -> NOT stripped
        let mixed_zip = temp.path().join("mixed.zip");
        {
            let mut writer = ZipWriter::new(fs::File::create(&mixed_zip).unwrap());
            let opts = zip_file_options();
            writer.start_file("ffmpeg", opts).unwrap();
            writer.write_all(b"bin").unwrap();
            writer.start_file("doc/manual.txt", opts).unwrap();
            writer.write_all(b"manual").unwrap();
            writer.finish().unwrap();
        }
        let out_mixed = temp.path().join("out_mixed");
        extract_zip_to_directory_stripping_common_root(&mixed_zip, &out_mixed).unwrap();
        assert!(out_mixed.join("ffmpeg").is_file());
        assert!(out_mixed.join("doc/manual.txt").is_file());
    }
}
