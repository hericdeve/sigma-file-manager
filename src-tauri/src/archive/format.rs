// SPDX-License-Identifier: GPL-3.0-or-later
// License: GNU GPLv3 or later. See the license file in the project root for more information.
// Copyright © 2021 - present Aleksey Hoffman. All rights reserved.

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveFormat {
    Zip,
    Tar,
    TarGz,
    TarXz,
    TarBz2,
    SevenZip,
}

pub const COMPOUND_EXTENSIONS: &[(&str, ArchiveFormat)] = &[
    (".tar.gz", ArchiveFormat::TarGz),
    (".tar.xz", ArchiveFormat::TarXz),
    (".tar.bz2", ArchiveFormat::TarBz2),
    (".tgz", ArchiveFormat::TarGz),
    (".txz", ArchiveFormat::TarXz),
    (".tbz2", ArchiveFormat::TarBz2),
    (".tar", ArchiveFormat::Tar),
    (".zip", ArchiveFormat::Zip),
    (".7z", ArchiveFormat::SevenZip),
];

impl ArchiveFormat {
    pub fn from_path(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_str()?;
        let lower = name.to_lowercase();
        for &(ext, format) in COMPOUND_EXTENSIONS {
            if lower.ends_with(ext) {
                return Some(format);
            }
        }
        None
    }

    #[allow(dead_code)]
    pub fn from_extension(ext: &str) -> Option<Self> {
        let normalized = ext.trim().trim_start_matches('.').to_lowercase();
        match normalized.as_str() {
            "zip" => Some(Self::Zip),
            "tar" => Some(Self::Tar),
            "tar.gz" | "tgz" | "gz" => Some(Self::TarGz),
            "tar.xz" | "txz" | "xz" => Some(Self::TarXz),
            "tar.bz2" | "tbz2" | "bz2" => Some(Self::TarBz2),
            "7z" => Some(Self::SevenZip),
            _ => None,
        }
    }

    #[allow(dead_code)]
    pub fn default_extension(&self) -> &'static str {
        match self {
            Self::Zip => "zip",
            Self::Tar => "tar",
            Self::TarGz => "tar.gz",
            Self::TarXz => "tar.xz",
            Self::TarBz2 => "tar.bz2",
            Self::SevenZip => "7z",
        }
    }

    pub fn stem_from_path(path: &Path) -> Option<String> {
        let name = path.file_name()?.to_str()?;
        let lower = name.to_lowercase();
        for &(ext, _) in COMPOUND_EXTENSIONS {
            if lower.ends_with(ext) {
                let stem = &name[..name.len() - ext.len()];
                if !stem.is_empty() {
                    return Some(stem.to_string());
                }
            }
        }
        path.file_stem().map(|s| s.to_string_lossy().into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_archive_formats() {
        assert_eq!(
            ArchiveFormat::from_path(Path::new("archive.zip")),
            Some(ArchiveFormat::Zip)
        );
        assert_eq!(
            ArchiveFormat::from_path(Path::new("bundle.tar.gz")),
            Some(ArchiveFormat::TarGz)
        );
        assert_eq!(
            ArchiveFormat::from_path(Path::new("bundle.tgz")),
            Some(ArchiveFormat::TarGz)
        );
        assert_eq!(
            ArchiveFormat::from_path(Path::new("archive.tar.xz")),
            Some(ArchiveFormat::TarXz)
        );
        assert_eq!(
            ArchiveFormat::from_path(Path::new("archive.txz")),
            Some(ArchiveFormat::TarXz)
        );
        assert_eq!(
            ArchiveFormat::from_path(Path::new("archive.tar.bz2")),
            Some(ArchiveFormat::TarBz2)
        );
        assert_eq!(
            ArchiveFormat::from_path(Path::new("archive.tbz2")),
            Some(ArchiveFormat::TarBz2)
        );
        assert_eq!(
            ArchiveFormat::from_path(Path::new("archive.tar")),
            Some(ArchiveFormat::Tar)
        );
        assert_eq!(
            ArchiveFormat::from_path(Path::new("archive.7z")),
            Some(ArchiveFormat::SevenZip)
        );
        assert_eq!(ArchiveFormat::from_path(Path::new("file.txt")), None);
        assert_eq!(ArchiveFormat::from_path(Path::new("file.tar.gz.bak")), None);
    }

    #[test]
    fn extracts_stems_correctly() {
        assert_eq!(
            ArchiveFormat::stem_from_path(Path::new("my-project.tar.gz")).as_deref(),
            Some("my-project")
        );
        assert_eq!(
            ArchiveFormat::stem_from_path(Path::new("my-project.tar.xz")).as_deref(),
            Some("my-project")
        );
        assert_eq!(
            ArchiveFormat::stem_from_path(Path::new("archive.zip")).as_deref(),
            Some("archive")
        );
        assert_eq!(
            ArchiveFormat::stem_from_path(Path::new("package.7z")).as_deref(),
            Some("package")
        );
        assert_eq!(
            ArchiveFormat::stem_from_path(Path::new("UPPER.TAR.BZ2")).as_deref(),
            Some("UPPER")
        );
    }
}
