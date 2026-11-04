// SPDX-License-Identifier: GPL-3.0-or-later
// License: GNU GPLv3 or later. See the license file in the project root for more information.
// Copyright © 2021 - present Aleksey Hoffman. All rights reserved.

pub mod compress;
pub mod encoding;
pub mod extract;
pub mod format;
pub mod jobs;

#[allow(unused_imports)]
pub use extract::{
    extract_archive_to_directory, extract_archive_to_directory_with_sink,
    extract_zip_to_directory, extract_zip_to_directory_stripping_common_root,
    find_common_single_root_dir, is_safe_archive_relative_path, normalize_archive_relative_path,
};
#[allow(unused_imports)]
pub use format::ArchiveFormat;
