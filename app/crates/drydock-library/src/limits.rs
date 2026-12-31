// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Subspace Systems

use crate::LibraryError;

/// A manifest's JSON, in bytes (64 KiB).
pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;
/// One blob, in bytes (32 MiB).
pub const MAX_BLOB_BYTES: u64 = 32 * 1024 * 1024;
/// The answer to `GET /v1/items/{id}/versions/{n}/signature`, in bytes (1 KiB).
pub const MAX_SIGNATURE_BYTES: u64 = 1024;
/// A texture's width and its height, in pixels.
pub const MAX_TEXTURE_PX: u32 = 4096;
/// A handshake, a catalog page or a category tree, in bytes (1 MiB).
pub const MAX_JSON_BYTES: u64 = 1024 * 1024;
/// The answer to `GET /v1/items/{id}`: the item plus a manifest (128 KiB).
pub const MAX_ITEM_RESPONSE_BYTES: u64 = 128 * 1024;
/// Most items the client asks for in one catalog page.
pub const MAX_CATALOG_LIMIT: u32 = 100;
/// Most `base` moves the client follows in a row.
pub const MAX_MOVES: usize = 3;

/// Ok when `len` is at most [`MAX_MANIFEST_BYTES`]; otherwise `LibraryError::TooLarge`.
pub fn check_manifest_len(len: usize) -> Result<(), LibraryError> {
    if len <= MAX_MANIFEST_BYTES {
        Ok(())
    } else {
        Err(LibraryError::TooLarge)
    }
}

/// Ok when `size` is at most [`MAX_BLOB_BYTES`]; otherwise `LibraryError::TooLarge`.
pub fn check_blob_size(size: u64) -> Result<(), LibraryError> {
    if size <= MAX_BLOB_BYTES {
        Ok(())
    } else {
        Err(LibraryError::TooLarge)
    }
}

/// Ok when both sides are from 1 to [`MAX_TEXTURE_PX`] inclusive; otherwise
/// `LibraryError::TooLarge`.
pub fn check_texture_size(width: u32, height: u32) -> Result<(), LibraryError> {
    if (1..=MAX_TEXTURE_PX).contains(&width) && (1..=MAX_TEXTURE_PX).contains(&height) {
        Ok(())
    } else {
        Err(LibraryError::TooLarge)
    }
}
