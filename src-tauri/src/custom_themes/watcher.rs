// SPDX-License-Identifier: GPL-3.0-or-later
// License: GNU GPLv3 or later. See the license file in the project root for more information.
// Copyright © 2021 - present Aleksey Hoffman. All rights reserved.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use tauri::{AppHandle, Emitter};

use super::load_custom_themes;

const DEBOUNCE_DURATION: Duration = Duration::from_millis(500);

pub fn spawn_watcher(themes_dir: PathBuf, app: AppHandle) -> Option<RecommendedWatcher> {
    if let Err(e) = std::fs::create_dir_all(&themes_dir) {
        log::warn!("[custom-themes/watcher] Failed to create themes dir: {e}");
        return None;
    }

    let (tx, rx) = mpsc::channel::<notify::Result<Event>>();

    let mut watcher = match RecommendedWatcher::new(tx, notify::Config::default()) {
        Ok(w) => w,
        Err(e) => {
            log::warn!("[custom-themes/watcher] Failed to create watcher: {e}");
            return None;
        }
    };

    if let Err(e) = watcher.watch(&themes_dir, RecursiveMode::NonRecursive) {
        log::warn!(
            "[custom-themes/watcher] Failed to watch {}: {e}",
            themes_dir.display()
        );
        return None;
    }

    std::thread::Builder::new()
        .name("custom-themes-watcher".to_string())
        .spawn(move || debounce_loop(rx, &themes_dir, &app))
        .ok();

    Some(watcher)
}

fn debounce_loop(
    rx: mpsc::Receiver<notify::Result<Event>>,
    themes_dir: &Path,
    app: &AppHandle,
) {
    while let Ok(first) = rx.recv() {
        match first {
            Err(e) => {
                log::warn!("[custom-themes/watcher] Watch error: {e}");
                continue;
            }
            Ok(event)
                if matches!(
                    event.kind,
                    notify::EventKind::Access(_)
                        | notify::EventKind::Modify(notify::event::ModifyKind::Metadata(_))
                ) =>
            {
                continue;
            }
            Ok(_) => {}
        }

        drain_within(&rx, DEBOUNCE_DURATION);
        reload_and_emit(themes_dir, app);
    }
}

fn drain_within(rx: &mpsc::Receiver<notify::Result<Event>>, window: Duration) {
    let deadline = std::time::Instant::now() + window;
    while let Some(remaining) = deadline.checked_duration_since(std::time::Instant::now()) {
        if remaining.is_zero() {
            break;
        }
        match rx.recv_timeout(remaining) {
            Ok(_) => {}
            Err(mpsc::RecvTimeoutError::Timeout) => break,
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn reload_and_emit(themes_dir: &Path, app: &AppHandle) {
    let themes = load_custom_themes(themes_dir);
    log::info!(
        "[custom-themes] Detected themes folder change, emitting {} custom themes",
        themes.len()
    );
    let _ = app.emit("custom-themes:changed", &themes);
}
