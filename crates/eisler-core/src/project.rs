//! # Generic Project Loader (`.brd`, `.zip`, or Local Folder)
//!
//! Loads **any** user-supplied PCB boardview source without hardcoding board
//! names, directory structures, or external utilities:
//! - A single `.brd` binary file.
//! - A `.zip` archive containing a nested boardview project (`.brd`, optional
//!   `.jrl` journal metadata, optional companion `.pdf` schematics), extracted
//!   strictly **in memory** so no temporary files are left on disk.
//! - A local directory scanned recursively for `.brd` files and companions.

use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use thiserror::Error;
use zip::ZipArchive;

use crate::formats::{parse_auto, ParseError};
use crate::model::BoardModel;
use crate::spatial::SpatialIndex;

/// Errors that can occur when loading a board file, archive, or project directory.
#[derive(Debug, Error)]
pub enum ProjectError {
    #[error("path does not exist: {0}")]
    NotFound(String),

    #[error("no supported .brd layout file found in {0}")]
    NoBoardFileFound(String),

    #[error("I/O error while reading {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("invalid ZIP archive {path}: {source}")]
    Zip {
        path: String,
        #[source]
        source: zip::result::ZipError,
    },

    #[error("failed to parse PCB layout: {0}")]
    Parse(#[from] ParseError),
}

/// A fully loaded, read-only PCB project pairing the [`BoardModel`] with its
/// prebuilt R-tree [`SpatialIndex`].
pub struct LoadedProject {
    /// Complete parsed geometry, layers, components, pads, nets, tracks, and pours.
    pub board: BoardModel,
    /// Prebuilt `O(log N)` spatial index for hover/click hit-testing and proximity queries.
    pub spatial: SpatialIndex,
}

impl LoadedProject {
    /// Wraps a parsed [`BoardModel`] and constructs its spatial R-tree index.
    pub fn from_board(board: BoardModel) -> Self {
        let spatial = SpatialIndex::build(&board);
        Self { board, spatial }
    }
}

/// Loads any `.brd` file, `.zip` bundle, or local project directory from disk.
pub fn load_project_from_path(path: impl AsRef<Path>) -> Result<LoadedProject, ProjectError> {
    let path = path.as_ref();
    if !path.exists() {
        return Err(ProjectError::NotFound(path.display().to_string()));
    }

    if path.is_dir() {
        return load_from_directory(path);
    }

    let bytes = fs::read(path).map_err(|source| ProjectError::Io {
        path: path.display().to_string(),
        source,
    })?;
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("board.brd");

    load_project_from_bytes(&bytes, file_name, &path.display().to_string())
}

/// Loads a PCB project directly from an in-memory byte slice (used by browser
/// drag-and-drop uploads as well as disk loading).
///
/// Automatically detects ZIP archives (`PK\x03\x04`) vs raw binary `.brd` files.
pub fn load_project_from_bytes(
    bytes: &[u8],
    file_name: &str,
    source_path: &str,
) -> Result<LoadedProject, ProjectError> {
    let is_zip = bytes.len() >= 4 && bytes[0] == b'P' && bytes[1] == b'K' && bytes[2] == 0x03;

    if is_zip || file_name.to_ascii_lowercase().ends_with(".zip") {
        return load_from_zip_bytes(bytes, source_path);
    }

    let board_name = Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(file_name);

    let mut board = parse_auto(bytes, board_name, source_path)?;
    board.discovered_files = vec![file_name.to_string()];
    Ok(LoadedProject::from_board(board))
}

/// Extracts a `.zip` archive strictly in memory, cataloging companion files and
/// parsing the largest discovered `.brd` layout file inside it.
fn load_from_zip_bytes(bytes: &[u8], source_path: &str) -> Result<LoadedProject, ProjectError> {
    let cursor = Cursor::new(bytes);
    let mut archive = ZipArchive::new(cursor).map_err(|source| ProjectError::Zip {
        path: source_path.to_string(),
        source,
    })?;

    let mut discovered_files: Vec<String> = Vec::new();
    let mut best_brd_index: Option<(usize, u64, String)> = None;

    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(|source| ProjectError::Zip {
            path: source_path.to_string(),
            source,
        })?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        discovered_files.push(name.clone());

        if name.to_ascii_lowercase().ends_with(".brd") {
            let size = entry.size();
            if best_brd_index
                .as_ref()
                .map(|(_, best_sz, _)| size > *best_sz)
                .unwrap_or(true)
            {
                best_brd_index = Some((i, size, name));
            }
        }
    }

    let Some((idx, size, entry_name)) = best_brd_index else {
        return Err(ProjectError::NoBoardFileFound(source_path.to_string()));
    };

    let mut entry = archive.by_index(idx).map_err(|source| ProjectError::Zip {
        path: source_path.to_string(),
        source,
    })?;
    let mut brd_bytes = Vec::with_capacity(size as usize);
    entry
        .read_to_end(&mut brd_bytes)
        .map_err(|source| ProjectError::Io {
            path: format!("{source_path}!/{entry_name}"),
            source,
        })?;

    let board_name = Path::new(&entry_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("board");

    let mut board = parse_auto(&brd_bytes, board_name, source_path)?;
    board.discovered_files = discovered_files;
    Ok(LoadedProject::from_board(board))
}

/// Recursively scans a local directory for `.brd` or `.zip` boardview projects.
fn load_from_directory(dir: &Path) -> Result<LoadedProject, ProjectError> {
    let mut files: Vec<PathBuf> = Vec::new();
    collect_files_recursive(dir, &mut files, 0)?;

    let discovered: Vec<String> = files
        .iter()
        .filter_map(|p| {
            p.strip_prefix(dir)
                .ok()
                .map(|rel| rel.to_string_lossy().replace('\\', "/"))
        })
        .collect();

    // Prefer the largest `.brd` file directly inside the folder; otherwise fall back to `.zip`.
    let best_brd = files
        .iter()
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("brd"))
                .unwrap_or(false)
        })
        .max_by_key(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(0));

    if let Some(brd_path) = best_brd {
        let bytes = fs::read(brd_path).map_err(|source| ProjectError::Io {
            path: brd_path.display().to_string(),
            source,
        })?;
        let board_name = brd_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("board");
        let mut board = parse_auto(&bytes, board_name, &dir.display().to_string())?;
        board.discovered_files = discovered;
        return Ok(LoadedProject::from_board(board));
    }

    let best_zip = files
        .iter()
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("zip"))
                .unwrap_or(false)
        })
        .max_by_key(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(0));

    if let Some(zip_path) = best_zip {
        return load_project_from_path(zip_path);
    }

    Err(ProjectError::NoBoardFileFound(dir.display().to_string()))
}

/// Depth-limited recursive directory walk (max depth 6 to prevent symlink cycles).
fn collect_files_recursive(
    dir: &Path,
    out: &mut Vec<PathBuf>,
    depth: usize,
) -> Result<(), ProjectError> {
    if depth > 6 {
        return Ok(());
    }
    let rd = fs::read_dir(dir).map_err(|source| ProjectError::Io {
        path: dir.display().to_string(),
        source,
    })?;
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_files_recursive(&p, out, depth + 1)?;
        } else if p.is_file() {
            out.push(p);
        }
    }
    Ok(())
}
