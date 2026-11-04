// SPDX-License-Identifier: GPL-3.0-or-later
// License: GNU GPLv3 or later. See the license file in the project root for more information.
// Copyright © 2021 - present Aleksey Hoffman. All rights reserved.

use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;
use zip::ZipWriter;

use crate::utils::{normalize_path, unique_path_with_index};

use super::extract::copy_with_periodic_cancel;
use super::format::ArchiveFormat;
use super::jobs::{
    ProgressSink, ARCHIVE_ERROR_DESTINATION_INSIDE_SELECTED_FOLDER, ARCHIVE_JOB_CANCELLED,
};

pub struct CancelCheckReader<'a, R: Read> {
    pub inner: R,
    pub sink: Option<&'a ProgressSink>,
}

impl<'a, R: Read> Read for CancelCheckReader<'a, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if let Some(sink) = self.sink {
            if let Err(msg) = sink.check_cancelled() {
                return Err(std::io::Error::new(std::io::ErrorKind::Interrupted, msg));
            }
        }
        self.inner.read(buf)
    }
}

fn path_to_archive_entry_path(path: &Path) -> String {
    normalize_path(&path.to_string_lossy())
}

fn zip_file_options() -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)
}

fn build_archive_entries(sources: &[PathBuf]) -> Result<Vec<(PathBuf, String)>, String> {
    let mut result: Vec<(PathBuf, String)> = Vec::new();

    for source in sources {
        if source.is_file() {
            let name = source
                .file_name()
                .and_then(|value| value.to_str())
                .ok_or_else(|| "Invalid file name".to_string())?;
            let entry_path = path_to_archive_entry_path(Path::new(name));
            result.push((source.clone(), entry_path));
        } else if source.is_dir() {
            let root_name = source
                .file_name()
                .and_then(|value| value.to_str())
                .ok_or_else(|| "Invalid directory name".to_string())?;
            let root_entry = path_to_archive_entry_path(Path::new(root_name));

            for walk_entry in WalkDir::new(source).follow_links(false).into_iter() {
                let walk_entry = walk_entry.map_err(|error| error.to_string())?;
                let entry_path = walk_entry.path();
                let relative = entry_path
                    .strip_prefix(source)
                    .map_err(|error| error.to_string())?;

                let archive_path = if relative.as_os_str().is_empty() {
                    format!("{}/", root_entry)
                } else if walk_entry.file_type().is_dir() {
                    format!("{}/{}/", root_entry, path_to_archive_entry_path(relative))
                } else {
                    format!("{}/{}", root_entry, path_to_archive_entry_path(relative))
                };

                result.push((entry_path.to_path_buf(), archive_path));
            }
        }
    }

    let mut seen = HashSet::new();
    for (_, archive_path) in &result {
        if !seen.insert(archive_path.clone()) {
            return Err(format!("Duplicate entry name in archive: {}", archive_path));
        }
    }

    Ok(result)
}

fn prepare_compression_sources_and_destination(
    source_paths: &[PathBuf],
    destination_archive: &Path,
) -> Result<(Vec<PathBuf>, PathBuf), String> {
    if source_paths.is_empty() {
        return Err("No sources to compress".to_string());
    }

    let mut canonical_sources = Vec::new();
    for path in source_paths {
        let canonical = path
            .canonicalize()
            .map_err(|error| format!("Failed to resolve path: {}", error))?;
        if !canonical.exists() {
            return Err(format!("Path does not exist: {}", canonical.display()));
        }
        canonical_sources.push(canonical);
    }

    let dest_path = destination_archive.to_path_buf();
    let parent = dest_path
        .parent()
        .ok_or_else(|| "Invalid destination path".to_string())?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;

    let parent_canonical = parent
        .canonicalize()
        .map_err(|error| format!("Failed to resolve destination folder: {}", error))?;
    let dest_canonical = parent_canonical.join(
        dest_path
            .file_name()
            .ok_or_else(|| "Invalid destination file name".to_string())?,
    );

    for source in &canonical_sources {
        if source == &dest_canonical {
            return Err("Cannot compress the archive into itself".to_string());
        }
        if source.is_dir() && dest_canonical.starts_with(source) {
            return Err(ARCHIVE_ERROR_DESTINATION_INSIDE_SELECTED_FOLDER.to_string());
        }
    }

    Ok((canonical_sources, dest_path))
}

fn write_tar_archive<W: std::io::Write>(
    writer: W,
    entries: &[(PathBuf, String)],
    sink: Option<&ProgressSink>,
) -> Result<W, String> {
    let mut tar_builder = tar::Builder::new(writer);
    let total_entries = entries.len().max(1) as u32;

    for (entry_index, (disk_path, archive_path)) in entries.iter().enumerate() {
        if let Some(progress_sink) = sink {
            progress_sink.check_cancelled()?;
            let percent = ((entry_index as u32 + 1) * 100 / total_entries).min(100);
            progress_sink.report(percent, archive_path.clone());
        }

        let is_dir = archive_path.ends_with('/');
        let clean_path = archive_path.trim_end_matches('/');

        if is_dir {
            tar_builder
                .append_dir(clean_path, disk_path)
                .map_err(|e| format!("Failed to append directory to tar: {}", e))?;
        } else {
            let file = fs::File::open(disk_path).map_err(|e| e.to_string())?;
            let mut cancel_reader = CancelCheckReader { inner: file, sink };
            let mut header = tar::Header::new_gnu();
            let metadata = fs::metadata(disk_path).map_err(|e| e.to_string())?;
            header.set_metadata(&metadata);
            header.set_size(metadata.len());
            header.set_cksum();
            tar_builder
                .append_data(&mut header, clean_path, &mut cancel_reader)
                .map_err(|e| {
                    if e.kind() == std::io::ErrorKind::Interrupted {
                        ARCHIVE_JOB_CANCELLED.to_string()
                    } else {
                        format!("Failed to append file to tar: {}", e)
                    }
                })?;
        }
    }

    tar_builder
        .finish()
        .map_err(|e| format!("Failed to finalize tar: {}", e))?;
    tar_builder
        .into_inner()
        .map_err(|e| format!("Failed to close tar: {}", e))
}

fn create_sevenz_archive(
    entries: &[(PathBuf, String)],
    dest_path: &Path,
    sink: Option<&ProgressSink>,
) -> Result<(), String> {
    let total_entries = entries.len().max(1) as u32;
    let mut sz = sevenz_rust::SevenZWriter::create(dest_path).map_err(|e| e.to_string())?;

    for (entry_index, (disk_path, archive_path)) in entries.iter().enumerate() {
        if let Some(progress_sink) = sink {
            progress_sink.check_cancelled()?;
            let percent = ((entry_index as u32 + 1) * 100 / total_entries).min(100);
            progress_sink.report(percent, archive_path.clone());
        }

        let is_dir = archive_path.ends_with('/');
        let clean_path = archive_path.trim_end_matches('/');
        let mut entry = sevenz_rust::SevenZArchiveEntry::from_path(disk_path, clean_path.to_string());

        if is_dir {
            entry.is_directory = true;
            entry.has_stream = false;
            sz.push_archive_entry::<&[u8]>(entry, None)
                .map_err(|e| e.to_string())?;
        } else {
            let file = fs::File::open(disk_path).map_err(|e| e.to_string())?;
            let cancel_reader = CancelCheckReader { inner: file, sink };
            sz.push_archive_entry(entry, Some(cancel_reader))
                .map_err(|e| {
                    if e.to_string().contains(ARCHIVE_JOB_CANCELLED) {
                        ARCHIVE_JOB_CANCELLED.to_string()
                    } else {
                        e.to_string()
                    }
                })?;
        }
    }

    sz.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn create_zip_archive(
    entries: &[(PathBuf, String)],
    dest_path: &Path,
    sink: Option<&ProgressSink>,
) -> Result<(), String> {
    let total_entries = entries.len().max(1) as u32;
    let outfile = fs::File::create(dest_path).map_err(|error| error.to_string())?;
    let mut zip_writer = ZipWriter::new(outfile);
    let options = zip_file_options();

    for (entry_index, (disk_path, zip_path)) in entries.iter().enumerate() {
        if let Some(progress_sink) = sink {
            progress_sink.check_cancelled()?;
            let percent = ((entry_index as u32 + 1) * 100 / total_entries).min(100);
            progress_sink.report(percent, zip_path.clone());
        }

        if zip_path.ends_with('/') {
            zip_writer
                .add_directory(zip_path.clone(), options)
                .map_err(|error| format!("Failed to add directory to zip: {}", error))?;
        } else {
            zip_writer
                .start_file(zip_path, options)
                .map_err(|error| format!("Failed to start zip entry: {}", error))?;
            let mut source_file = fs::File::open(disk_path).map_err(|error| error.to_string())?;
            copy_with_periodic_cancel(&mut source_file, &mut zip_writer, sink)?;
        }
    }

    zip_writer
        .finish()
        .map_err(|error| format!("Failed to finalize zip: {}", error))?;

    Ok(())
}

pub fn create_archive_from_sources_with_sink(
    source_paths: &[PathBuf],
    destination_archive: &Path,
    sink: Option<&ProgressSink>,
) -> Result<(), String> {
    let (canonical_sources, dest_path) =
        prepare_compression_sources_and_destination(source_paths, destination_archive)?;
    let archive_entries = build_archive_entries(&canonical_sources)?;

    let format = ArchiveFormat::from_path(&dest_path).unwrap_or(ArchiveFormat::Zip);

    let compress_result = (|| -> Result<(), String> {
        match format {
            ArchiveFormat::Zip => create_zip_archive(&archive_entries, &dest_path, sink),
            ArchiveFormat::Tar => {
                let file = fs::File::create(&dest_path).map_err(|e| e.to_string())?;
                write_tar_archive(file, &archive_entries, sink)?;
                Ok(())
            }
            ArchiveFormat::TarGz => {
                let file = fs::File::create(&dest_path).map_err(|e| e.to_string())?;
                let encoder = flate2::write::GzEncoder::new(file, flate2::Compression::default());
                let finished = write_tar_archive(encoder, &archive_entries, sink)?;
                finished
                    .finish()
                    .map_err(|e| format!("Failed to finish gzip stream: {}", e))?;
                Ok(())
            }
            ArchiveFormat::TarXz => {
                let file = fs::File::create(&dest_path).map_err(|e| e.to_string())?;
                let encoder = xz2::write::XzEncoder::new(file, 6);
                let finished = write_tar_archive(encoder, &archive_entries, sink)?;
                finished
                    .finish()
                    .map_err(|e| format!("Failed to finish xz stream: {}", e))?;
                Ok(())
            }
            ArchiveFormat::TarBz2 => {
                let file = fs::File::create(&dest_path).map_err(|e| e.to_string())?;
                let encoder = bzip2::write::BzEncoder::new(file, bzip2::Compression::default());
                let finished = write_tar_archive(encoder, &archive_entries, sink)?;
                finished
                    .finish()
                    .map_err(|e| format!("Failed to finish bzip2 stream: {}", e))?;
                Ok(())
            }
            ArchiveFormat::SevenZip => create_sevenz_archive(&archive_entries, &dest_path, sink),
        }
    })();

    if matches!(
        compress_result.as_ref(),
        Err(message) if message.as_str() == ARCHIVE_JOB_CANCELLED
    ) {
        let _ = fs::remove_file(&dest_path);
    }

    compress_result
}

#[allow(dead_code)]
pub fn create_zip_from_sources_with_sink(
    source_paths: &[PathBuf],
    destination_zip: &Path,
    sink: Option<&ProgressSink>,
) -> Result<(), String> {
    create_archive_from_sources_with_sink(source_paths, destination_zip, sink)
}

pub fn unique_archive_destination(base: &Path) -> PathBuf {
    if !base.exists() {
        return base.to_path_buf();
    }
    let parent = base.parent().unwrap_or(Path::new(""));
    let stem = ArchiveFormat::stem_from_path(base).unwrap_or_else(|| "archive".to_string());
    let ext = base
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|name| {
            let lower = name.to_lowercase();
            for &(candidate_ext, _) in super::format::COMPOUND_EXTENSIONS {
                if lower.ends_with(candidate_ext) {
                    return Some(candidate_ext);
                }
            }
            None
        })
        .unwrap_or(".zip");

    let mut index = 1;
    loop {
        let candidate = parent.join(format!("{} ({}){}", stem, index, ext));
        if !candidate.exists() {
            return candidate;
        }
        index += 1;
    }
}

#[allow(dead_code)]
pub fn unique_zip_destination(base: &Path) -> PathBuf {
    unique_path_with_index(base, 1, "archive", Some("zip"), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_archive_destination_preserves_compound_extensions() {
        let temp = tempfile::tempdir().unwrap();
        let target = temp.path().join("my-bundle.tar.gz");
        fs::write(&target, b"dummy").unwrap();

        let unique = unique_archive_destination(&target);
        assert_eq!(
            unique.file_name().unwrap().to_str().unwrap(),
            "my-bundle (1).tar.gz"
        );
    }

    #[test]
    fn round_trip_tar_gz_creation() {
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("sample.txt");
        fs::write(&src, b"sample content").unwrap();

        let archive = temp.path().join("out.tar.gz");
        create_archive_from_sources_with_sink(&[src], &archive, None).unwrap();
        assert!(archive.exists());
    }

    #[test]
    fn round_trip_7z_creation() {
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("sample7z.txt");
        fs::write(&src, b"7z sample content").unwrap();

        let archive = temp.path().join("out.7z");
        create_archive_from_sources_with_sink(&[src], &archive, None).unwrap();
        assert!(archive.exists());
    }
}
