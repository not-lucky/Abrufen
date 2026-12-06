//! Atomic deterministic Anki 23.10+ `.apkg` writer emitting native Schema 18
//! `.anki21b` (zstd-compressed SQLite with protobuf `notetypes`, `fields`, `templates`,
//! `decks`, `deck_config`, `config`, and `tags` tables) plus zstd protobuf `MediaEntries`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use abrufen_render::BundledMedia;
use rusqlite::{Connection, params};
use sha1::{Digest, Sha1};
use tempfile::NamedTempFile;
use thiserror::Error;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use crate::CompiledNote;
use crate::ids::{card_id, deck_id, field_csum, note_guid, note_id};
use crate::models::{canonical_models, compose_stylesheet};

/// Canonical fixed epoch timestamp (`2020-01-01T00:00:00Z` in seconds) for reproducible `.apkg` builds.
const FIXED_EPOCH_SECS: i64 = 1_577_836_800;
/// Canonical fixed epoch timestamp in milliseconds for `col.mod` and `col.scm`.
const FIXED_EPOCH_MS: i64 = 1_577_836_800_000;

/// Controls `.apkg` ZIP archive timestamp determinism.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TimestampMode {
    /// Fixed canonical epoch `2020-01-01T00:00:00Z` for byte-reproducible builds.
    #[default]
    FixedEpoch,
    /// Current wall-clock timestamp.
    Now,
}

/// Anki 23.10+ protobuf `MediaEntries` wire format.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MediaEntries {
    /// Ordered media entries corresponding to numbered ZIP files `"0"`, `"1"`, ...
    pub entries: Vec<MediaEntry>,
}

/// Single entry inside Anki's protobuf [`MediaEntries`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MediaEntry {
    /// Media filename inside `collection.media`.
    pub name: String,
    /// Uncompressed file size in bytes.
    pub size: u32,
    /// 20-byte SHA-1 digest of the uncompressed file bytes.
    pub sha1: Vec<u8>,
}

impl MediaEntries {
    /// Encodes this [`MediaEntries`] message into proto3 wire bytes.
    #[must_use]
    pub fn encode_protobuf(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut entry_buf = Vec::new();
        for entry in &self.entries {
            entry_buf.clear();
            entry.encode_into(&mut entry_buf);
            // Field 1, wire type 2 (length-delimited): tag = (1 << 3) | 2 = 0x0A
            out.push(0x0A);
            encode_varint(entry_buf.len() as u64, &mut out);
            out.extend_from_slice(&entry_buf);
        }
        out
    }

    /// Decodes a [`MediaEntries`] message from proto3 wire bytes.
    pub fn decode_protobuf(mut input: &[u8]) -> Result<Self, ApkgError> {
        let mut entries = Vec::new();
        while !input.is_empty() {
            let tag = decode_varint(&mut input)?;
            let field_num = tag >> 3;
            let wire_type = tag & 0x07;
            match (field_num, wire_type) {
                (1, 2) => {
                    let payload = decode_length_delimited(&mut input)?;
                    entries.push(MediaEntry::decode_protobuf(payload)?);
                }
                _ => skip_unknown_field(&mut input, wire_type)?,
            }
        }
        Ok(Self { entries })
    }
}

impl MediaEntry {
    fn encode_into(&self, out: &mut Vec<u8>) {
        if !self.name.is_empty() {
            encode_bytes_field(1, self.name.as_bytes(), out);
        }
        if self.size != 0 {
            encode_varint_field(2, u64::from(self.size), out);
        }
        if !self.sha1.is_empty() {
            encode_bytes_field(3, &self.sha1, out);
        }
    }

    fn decode_protobuf(mut input: &[u8]) -> Result<Self, ApkgError> {
        let mut entry = Self::default();
        while !input.is_empty() {
            let tag = decode_varint(&mut input)?;
            let field_num = tag >> 3;
            let wire_type = tag & 0x07;
            match (field_num, wire_type) {
                (1, 2) => {
                    let bytes = decode_length_delimited(&mut input)?;
                    entry.name = String::from_utf8(bytes.to_vec()).map_err(|e| {
                        ApkgError::Protobuf(format!("invalid UTF-8 in media name: {e}"))
                    })?;
                }
                (2, 0) => {
                    let v = decode_varint(&mut input)?;
                    entry.size = u32::try_from(v)
                        .map_err(|_| ApkgError::Protobuf(format!("media size exceeds u32: {v}")))?;
                }
                (3, 2) => {
                    let bytes = decode_length_delimited(&mut input)?;
                    entry.sha1 = bytes.to_vec();
                }
                _ => skip_unknown_field(&mut input, wire_type)?,
            }
        }
        Ok(entry)
    }
}

/// Registers Anki's case-insensitive `unicase` SQLite collation on `conn`.
///
/// Anki Schema 18 declares `COLLATE unicase` on `notetypes.name`, `fields.name`,
/// `templates.name`, `decks.name`, `deck_config.name`, and `tags.tag`. Call this before
/// executing DDL or querying those columns in tests or inspection tools.
pub fn register_unicase_collation(conn: &Connection) -> Result<(), rusqlite::Error> {
    conn.create_collation("unicase", |a, b| a.to_lowercase().cmp(&b.to_lowercase()))
}

// ---------------------------------------------------------------------------
// Minimal proto3 wire-format helpers for Anki Schema 18 config blobs.
// Field numbers match Anki `rslib` (`proto/anki/{notetypes,decks,deck_config}.proto`).
// ---------------------------------------------------------------------------

fn encode_varint(mut value: u64, out: &mut Vec<u8>) {
    loop {
        let byte = (value & 0x7F) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
}

fn encode_varint_field(field_num: u64, value: u64, out: &mut Vec<u8>) {
    if value == 0 {
        return;
    }
    encode_varint(field_num << 3, out);
    encode_varint(value, out);
}

fn encode_bytes_field(field_num: u64, bytes: &[u8], out: &mut Vec<u8>) {
    if bytes.is_empty() {
        return;
    }
    encode_varint((field_num << 3) | 2, out);
    encode_varint(bytes.len() as u64, out);
    out.extend_from_slice(bytes);
}

/// Encodes `anki.notetypes.Notetype.Config` (`notetypes.config` blob):
/// - `1`: `kind` (`0` = Normal, `1` = Cloze)
/// - `2`: `sort_field_idx` (`0`)
/// - `3`: `css`
/// - `5`: `latex_pre`
/// - `6`: `latex_post`
/// - `7`: `latex_svg` (`false`)
fn encode_notetype_config(model_type: u8, css: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(css.len() + 16);
    encode_varint_field(1, u64::from(model_type), &mut out);
    // sort_field_idx = 0 (proto3 default, omitted)
    encode_bytes_field(3, css.as_bytes(), &mut out);
    out
}

/// Encodes `anki.notetypes.Notetype.Field.Config` (`fields.config` blob):
/// - `1`: `sticky` (`false`)
/// - `2`: `rtl` (`false`)
/// - `3`: `font_name` (`"Arial"`)
/// - `4`: `font_size` (`20`)
fn encode_field_config() -> Vec<u8> {
    let mut out = Vec::with_capacity(16);
    encode_bytes_field(3, b"Arial", &mut out);
    encode_varint_field(4, 20, &mut out);
    out
}

/// Encodes `anki.notetypes.Notetype.Template.Config` (`templates.config` blob):
/// - `1`: `q_format`
/// - `2`: `a_format`
fn encode_template_config(qfmt: &str, afmt: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(qfmt.len() + afmt.len() + 16);
    encode_bytes_field(1, qfmt.as_bytes(), &mut out);
    encode_bytes_field(2, afmt.as_bytes(), &mut out);
    out
}

/// Encodes `anki.decks.DeckKind` (`decks.kind` blob) for a normal deck:
/// - `1`: `normal` (`Normal { config_id: 1 }` -> field `1` varint `1`).
fn encode_normal_deck_kind(config_id: u64) -> Vec<u8> {
    let mut normal = Vec::with_capacity(8);
    encode_varint_field(1, config_id, &mut normal);
    let mut out = Vec::with_capacity(normal.len() + 4);
    encode_bytes_field(1, &normal, &mut out);
    out
}

/// Encodes a valid default `anki.deck_config.DeckConfig.Config` (`deck_config.config` blob).
///
/// An empty proto3 payload decodes cleanly to `DeckConfig::Config::default()` across all Anki
/// Schema 18 releases (23.10–25.x+) without risking wire-type drift on versioned FSRS fields,
/// and preserves the importing user's existing `Default` (`id = 1`) deck options preset.
fn encode_default_deck_config() -> Vec<u8> {
    Vec::new()
}

fn decode_varint(input: &mut &[u8]) -> Result<u64, ApkgError> {
    let mut result: u64 = 0;
    let mut shift: u32 = 0;
    for (idx, &byte) in input.iter().enumerate() {
        if shift >= 64 || (shift == 63 && byte > 1) {
            return Err(ApkgError::Protobuf("varint overflow".to_owned()));
        }
        result |= u64::from(byte & 0x7F) << shift;
        if byte & 0x80 == 0 {
            *input = &input[idx + 1..];
            return Ok(result);
        }
        shift += 7;
    }
    Err(ApkgError::Protobuf("truncated varint".to_owned()))
}

fn decode_length_delimited<'a>(input: &mut &'a [u8]) -> Result<&'a [u8], ApkgError> {
    let len_u64 = decode_varint(input)?;
    let len = usize::try_from(len_u64)
        .map_err(|_| ApkgError::Protobuf("length exceeds usize".to_owned()))?;
    let Some((head, tail)) = input.split_at_checked(len) else {
        return Err(ApkgError::Protobuf(
            "truncated length-delimited field".to_owned(),
        ));
    };
    *input = tail;
    Ok(head)
}

fn skip_unknown_field(input: &mut &[u8], wire_type: u64) -> Result<(), ApkgError> {
    match wire_type {
        0 => {
            let _ = decode_varint(input)?;
            Ok(())
        }
        1 => {
            let Some((_, tail)) = input.split_at_checked(8) else {
                return Err(ApkgError::Protobuf("truncated 64-bit field".to_owned()));
            };
            *input = tail;
            Ok(())
        }
        2 => {
            let _ = decode_length_delimited(input)?;
            Ok(())
        }
        5 => {
            let Some((_, tail)) = input.split_at_checked(4) else {
                return Err(ApkgError::Protobuf("truncated 32-bit field".to_owned()));
            };
            *input = tail;
            Ok(())
        }
        other => Err(ApkgError::Protobuf(format!(
            "unsupported wire type {other}"
        ))),
    }
}

/// Errors returned while writing an `.apkg` package.
#[derive(Debug, Error)]
pub enum ApkgError {
    /// SQLite database creation or insert failure.
    #[error("SQLite error while building .apkg: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// ZIP archive failure.
    #[error("ZIP error while building .apkg: {0}")]
    Zip(#[from] zip::result::ZipError),
    /// Filesystem or zstd I/O error.
    #[error("I/O error writing '{}': {source}", path.display())]
    Io {
        /// Destination path.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },
    /// JSON serialization failure.
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
    /// Protobuf encoding or decoding failure.
    #[error("invalid protobuf payload: {0}")]
    Protobuf(String),
}

/// Owned representation of a note type (canonical or custom) ready for Schema 18 table insertion.
struct Schema18Notetype {
    id: i64,
    name: String,
    model_type: u8,
    fields: Vec<String>,
    templates: Vec<(String, String, String)>,
}

/// Writes compiled notes and media assets atomically into a modern Anki 23.10+ `.apkg` archive
/// using native Schema 18 SQLite tables inside `collection.anki21b`.
///
/// The emitted ZIP archive contains:
/// - `meta`: Uncompressed protobuf `PackageMetadata { version: VERSION_LATEST (3) }` (`[0x08, 0x03]`)
/// - `collection.anki21b`: Zstandard-compressed Schema 18 SQLite 3 database
/// - `media`: Zstandard-compressed Protocol Buffers [`MediaEntries`] payload
/// - `"0"`, `"1"`, ...: Zstandard-compressed numbered media entries
#[expect(
    clippy::too_many_lines,
    reason = "initializes native Schema 18 SQLite tables and emits modern .anki21b ZIP archive"
)]
pub fn write_apkg(
    output_path: &Path,
    notes: &[CompiledNote],
    media: &BTreeMap<String, BundledMedia>,
    custom_css: Option<&str>,
    timestamp_mode: TimestampMode,
) -> Result<(), ApkgError> {
    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|source| ApkgError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }

    let db_temp = NamedTempFile::new().map_err(|source| ApkgError::Io {
        path: output_path.to_path_buf(),
        source,
    })?;
    let mut conn = Connection::open(db_temp.path())?;
    register_unicase_collation(&conn)?;
    conn.execute_batch(
        "PRAGMA synchronous = OFF;
         PRAGMA journal_mode = MEMORY;
         PRAGMA temp_store = MEMORY;",
    )?;
    init_schema18(&conn)?;

    let full_css = compose_stylesheet(custom_css);

    // 1. Collect all canonical note types plus synthesized definitions for `type: custom` notes.
    let mut notetypes_by_id: BTreeMap<i64, Schema18Notetype> = BTreeMap::new();
    for m in canonical_models() {
        notetypes_by_id.insert(
            m.id,
            Schema18Notetype {
                id: m.id,
                name: m.name.to_owned(),
                model_type: m.model_type,
                fields: m.fields.iter().map(|&f| f.to_owned()).collect(),
                templates: m
                    .templates
                    .into_iter()
                    .map(|(n, q, a)| (n.to_owned(), q, a))
                    .collect(),
            },
        );
    }
    for note in notes {
        if notetypes_by_id.contains_key(&note.model_id) {
            continue;
        }
        let field_names: Vec<String> = match &note.custom_field_names {
            Some(names) if !names.is_empty() => names.clone(),
            _ => (0..note.fields.len())
                .map(|i| format!("Field {i}"))
                .collect(),
        };
        let first_field = field_names.first().map_or("Field 0", String::as_str);
        let qfmt = format!("{{{{{first_field}}}}}");
        let afmt = field_names
            .iter()
            .map(|f| format!("<div>{{{{{f}}}}}</div>"))
            .collect::<Vec<_>>()
            .join("\n");
        notetypes_by_id.insert(
            note.model_id,
            Schema18Notetype {
                id: note.model_id,
                name: note.model_name.clone(),
                model_type: 0,
                fields: field_names,
                templates: vec![("Card 1".to_owned(), qfmt, afmt)],
            },
        );
    }

    // 2. Collect decks deduplicated case-insensitively to satisfy `COLLATE unicase` UNIQUE
    // while keeping `cards.did` strictly consistent with `decks.id`.
    let mut decks_by_lower: BTreeMap<String, (i64, String)> = BTreeMap::new();
    decks_by_lower.insert("default".to_owned(), (1, "Default".to_owned()));
    for note in notes {
        let mut prefix = String::new();
        for segment in note.deck_name.split("::") {
            if !prefix.is_empty() {
                prefix.push_str("::");
            }
            prefix.push_str(segment);
            let lower = prefix.to_lowercase();
            decks_by_lower.entry(lower).or_insert_with(|| {
                let did = deck_id(&prefix);
                // Anki Schema 15+ stores hierarchical deck separators as `\x1f` in `decks.name`.
                let schema18_name = prefix.replace("::", "\x1f");
                (did, schema18_name)
            });
        }
    }

    let mut sorted_notes: Vec<&CompiledNote> = notes.iter().collect();
    sorted_notes.sort_by(|a, b| a.canonical_key.cmp(&b.canonical_key));

    {
        let tx = conn.transaction()?;

        // Schema 18 `col` row: `ver = 18` and empty strings for the retired Schema 11 JSON columns.
        tx.execute(
            "INSERT INTO col (id, crt, mod, scm, ver, dty, usn, ls, conf, models, decks, dconf, tags)
             VALUES (1, ?1, ?2, ?2, 18, 0, 0, 0, '', '', '', '', '')",
            params![FIXED_EPOCH_SECS, FIXED_EPOCH_MS],
        )?;

        // Standard Schema 18 `config` key-value entries (JSON-encoded BLOBs).
        let default_config_rows: &[(&str, &[u8])] = &[
            ("schedVer", b"2"),
            ("sched2021", b"true"),
            ("curDeck", b"1"),
            ("nextPos", b"1"),
            ("newSpread", b"0"),
            ("collapseTime", b"1200"),
            ("timeLim", b"0"),
            ("estTimes", b"true"),
            ("dueCounts", b"true"),
            ("addToCur", b"true"),
            ("sortType", b"\"noteFld\""),
            ("sortBackwards", b"false"),
        ];
        {
            let mut ins_cfg = tx
                .prepare("INSERT INTO config (key, usn, mtime_secs, val) VALUES (?1, 0, ?2, ?3)")?;
            for &(key, val) in default_config_rows {
                ins_cfg.execute(params![key, FIXED_EPOCH_SECS, val])?;
            }
        }

        // Default `deck_config` preset (`id = 1`, `"Default"`).
        let default_dconf_blob = encode_default_deck_config();
        tx.execute(
            "INSERT INTO deck_config (id, name, mtime_secs, usn, config) VALUES (1, 'Default', ?1, 0, ?2)",
            params![FIXED_EPOCH_SECS, default_dconf_blob],
        )?;

        // Normalized `notetypes`, `fields`, and `templates` tables.
        let field_cfg_blob = encode_field_config();
        {
            let mut ins_nt = tx.prepare(
                "INSERT INTO notetypes (id, name, mtime_secs, usn, config) VALUES (?1, ?2, ?3, -1, ?4)",
            )?;
            let mut ins_fld =
                tx.prepare("INSERT INTO fields (ntid, ord, name, config) VALUES (?1, ?2, ?3, ?4)")?;
            let mut ins_tmpl = tx.prepare(
                "INSERT INTO templates (ntid, ord, name, mtime_secs, usn, config) VALUES (?1, ?2, ?3, ?4, -1, ?5)",
            )?;
            for nt in notetypes_by_id.values() {
                let nt_cfg = encode_notetype_config(nt.model_type, &full_css);
                ins_nt.execute(params![nt.id, nt.name, FIXED_EPOCH_SECS, nt_cfg])?;
                for (ord, fname) in nt.fields.iter().enumerate() {
                    let ord_i64 = i64::try_from(ord).unwrap_or(0);
                    ins_fld.execute(params![nt.id, ord_i64, fname, field_cfg_blob])?;
                }
                for (ord, (tname, qfmt, afmt)) in nt.templates.iter().enumerate() {
                    let ord_i64 = i64::try_from(ord).unwrap_or(0);
                    let tmpl_cfg = encode_template_config(qfmt, afmt);
                    ins_tmpl.execute(params![nt.id, ord_i64, tname, FIXED_EPOCH_SECS, tmpl_cfg])?;
                }
            }
        }

        // Normalized `decks` table (empty proto3 `DeckCommon` + normal `DeckKind { config_id: 1 }`).
        let deck_common_blob: &[u8] = &[];
        let deck_kind_blob = encode_normal_deck_kind(1);
        {
            let mut ins_deck = tx.prepare(
                "INSERT INTO decks (id, name, mtime_secs, usn, common, kind) VALUES (?1, ?2, ?3, -1, ?4, ?5)",
            )?;
            for (did, schema18_name) in decks_by_lower.values() {
                ins_deck.execute(params![
                    did,
                    schema18_name,
                    FIXED_EPOCH_SECS,
                    deck_common_blob,
                    deck_kind_blob
                ])?;
            }
        }

        // `notes`, `cards`, and `tags` tables.
        let mut insert_note = tx.prepare(
            "INSERT INTO notes (id, guid, mid, mod, usn, tags, flds, sfld, csum, flags, data)
             VALUES (?1, ?2, ?3, ?4, -1, ?5, ?6, ?7, ?8, 0, '')",
        )?;
        let mut insert_card = tx.prepare(
            "INSERT INTO cards (id, nid, did, ord, mod, usn, type, queue, due, ivl, factor, reps, lapses, left, odue, odid, flags, data)
             VALUES (?1, ?2, ?3, ?4, ?5, -1, 0, ?6, 1, 0, 0, 0, 0, 0, 0, 0, 0, '')",
        )?;
        let mut unique_tags: BTreeSet<&str> = BTreeSet::new();

        for note in sorted_notes {
            let nid = note_id(&note.canonical_key);
            let guid = note_guid(&note.canonical_key);
            let did = decks_by_lower
                .get(&note.deck_name.to_lowercase())
                .map_or_else(|| deck_id(&note.deck_name), |(id, _)| *id);
            let flds = note.fields.join("\x1f");
            let sfld = note.fields.first().map_or("", String::as_str);
            let csum = field_csum(sfld);
            let tags_str = if note.tags.is_empty() {
                String::new()
            } else {
                for tag in &note.tags {
                    unique_tags.insert(tag.as_str());
                }
                format!(" {} ", note.tags.join(" "))
            };

            insert_note.execute(params![
                nid,
                guid,
                note.model_id,
                FIXED_EPOCH_SECS,
                tags_str,
                flds,
                sfld,
                csum
            ])?;

            let queue = if note.suspended { -1 } else { 0 };
            if note.card_ordinals.is_empty() {
                for ord in 0..note.card_count {
                    let cid = card_id(&note.canonical_key, ord);
                    insert_card.execute(params![cid, nid, did, ord, FIXED_EPOCH_SECS, queue])?;
                }
            } else {
                for &ord in &note.card_ordinals {
                    let cid = card_id(&note.canonical_key, ord);
                    insert_card.execute(params![cid, nid, did, ord, FIXED_EPOCH_SECS, queue])?;
                }
            }
        }

        {
            let mut ins_tag = tx.prepare(
                "INSERT OR IGNORE INTO tags (tag, usn, collapsed, config) VALUES (?1, -1, 0, NULL)",
            )?;
            for tag in unique_tags {
                ins_tag.execute(params![tag])?;
            }
        }

        drop(insert_note);
        drop(insert_card);
        tx.commit()?;
    }

    drop(conn);
    let db_bytes = fs::read(db_temp.path()).map_err(|source| ApkgError::Io {
        path: db_temp.path().to_path_buf(),
        source,
    })?;

    let parent_dir = output_path.parent().unwrap_or_else(|| Path::new("."));
    let tmp_zip = NamedTempFile::new_in(parent_dir).map_err(|source| ApkgError::Io {
        path: output_path.to_path_buf(),
        source,
    })?;
    {
        let file: File = tmp_zip.reopen().map_err(|source| ApkgError::Io {
            path: output_path.to_path_buf(),
            source,
        })?;
        let mut zip = ZipWriter::new(file);
        let mut stored_opts =
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        if timestamp_mode == TimestampMode::FixedEpoch {
            stored_opts = stored_opts.last_modified_time(
                DateTime::from_date_and_time(2020, 1, 1, 0, 0, 0).expect("valid epoch"),
            );
        }

        // Anki 23.10+ requires an uncompressed `meta` protobuf entry declaring
        // `PackageMetadata { version: VERSION_LATEST (3) }` (`field 1, varint 3`).
        zip.start_file("meta", stored_opts)?;
        zip.write_all(&[0x08, 0x03])
            .map_err(|source| ApkgError::Io {
                path: output_path.to_path_buf(),
                source,
            })?;

        let db_zstd = zstd::bulk::compress(&db_bytes, 3).map_err(|source| ApkgError::Io {
            path: output_path.to_path_buf(),
            source,
        })?;
        zip.start_file("collection.anki21b", stored_opts)?;
        zip.write_all(&db_zstd).map_err(|source| ApkgError::Io {
            path: output_path.to_path_buf(),
            source,
        })?;

        let mut entries = Vec::with_capacity(media.len());
        for (idx, item) in media.values().enumerate() {
            let mut hasher = Sha1::new();
            hasher.update(&item.bytes);
            let sha1 = hasher.finalize().to_vec();
            let size = u32::try_from(item.bytes.len()).unwrap_or(u32::MAX);
            entries.push(MediaEntry {
                name: item.anki_filename.clone(),
                size,
                sha1,
            });

            let compressed =
                zstd::bulk::compress(&item.bytes, 3).map_err(|source| ApkgError::Io {
                    path: output_path.to_path_buf(),
                    source,
                })?;
            zip.start_file(idx.to_string(), stored_opts)?;
            zip.write_all(&compressed).map_err(|source| ApkgError::Io {
                path: output_path.to_path_buf(),
                source,
            })?;
        }

        let proto_bytes = MediaEntries { entries }.encode_protobuf();
        let media_zstd = zstd::bulk::compress(&proto_bytes, 3).map_err(|source| ApkgError::Io {
            path: output_path.to_path_buf(),
            source,
        })?;
        zip.start_file("media", stored_opts)?;
        zip.write_all(&media_zstd).map_err(|source| ApkgError::Io {
            path: output_path.to_path_buf(),
            source,
        })?;

        zip.finish()?;
    }

    tmp_zip.persist(output_path).map_err(|err| ApkgError::Io {
        path: output_path.to_path_buf(),
        source: err.error,
    })?;

    Ok(())
}

/// SQL DDL for Anki's native Schema 18 SQLite tables and indexes.
const SCHEMA18_DDL: &str = "CREATE TABLE col (
            id integer PRIMARY KEY,
            crt integer NOT NULL,
            mod integer NOT NULL,
            scm integer NOT NULL,
            ver integer NOT NULL,
            dty integer NOT NULL,
            usn integer NOT NULL,
            ls integer NOT NULL,
            conf text NOT NULL,
            models text NOT NULL,
            decks text NOT NULL,
            dconf text NOT NULL,
            tags text NOT NULL
        );
        CREATE TABLE notes (
            id integer PRIMARY KEY,
            guid text NOT NULL,
            mid integer NOT NULL,
            mod integer NOT NULL,
            usn integer NOT NULL,
            tags text NOT NULL,
            flds text NOT NULL,
            sfld integer NOT NULL,
            csum integer NOT NULL,
            flags integer NOT NULL,
            data text NOT NULL
        );
        CREATE TABLE cards (
            id integer PRIMARY KEY,
            nid integer NOT NULL,
            did integer NOT NULL,
            ord integer NOT NULL,
            mod integer NOT NULL,
            usn integer NOT NULL,
            type integer NOT NULL,
            queue integer NOT NULL,
            due integer NOT NULL,
            ivl integer NOT NULL,
            factor integer NOT NULL,
            reps integer NOT NULL,
            lapses integer NOT NULL,
            left integer NOT NULL,
            odue integer NOT NULL,
            odid integer NOT NULL,
            flags integer NOT NULL,
            data text NOT NULL
        );
        CREATE TABLE revlog (
            id integer PRIMARY KEY,
            cid integer NOT NULL,
            usn integer NOT NULL,
            ease integer NOT NULL,
            ivl integer NOT NULL,
            lastIvl integer NOT NULL,
            factor integer NOT NULL,
            time integer NOT NULL,
            type integer NOT NULL
        );
        CREATE TABLE graves (
            oid integer NOT NULL,
            type integer NOT NULL,
            usn integer NOT NULL
        );
        CREATE TABLE config (
            key text NOT NULL PRIMARY KEY,
            usn integer NOT NULL,
            mtime_secs integer NOT NULL,
            val blob NOT NULL
        ) WITHOUT ROWID;
        CREATE TABLE deck_config (
            id integer PRIMARY KEY NOT NULL,
            name text NOT NULL COLLATE unicase,
            mtime_secs integer NOT NULL,
            usn integer NOT NULL,
            config blob NOT NULL
        );
        CREATE TABLE decks (
            id integer PRIMARY KEY NOT NULL,
            name text NOT NULL COLLATE unicase,
            mtime_secs integer NOT NULL,
            usn integer NOT NULL,
            common blob NOT NULL,
            kind blob NOT NULL
        );
        CREATE TABLE notetypes (
            id integer NOT NULL PRIMARY KEY,
            name text NOT NULL COLLATE unicase,
            mtime_secs integer NOT NULL,
            usn integer NOT NULL,
            config blob NOT NULL
        );
        CREATE TABLE fields (
            ntid integer NOT NULL,
            ord integer NOT NULL,
            name text NOT NULL COLLATE unicase,
            config blob NOT NULL,
            PRIMARY KEY (ntid, ord)
        ) WITHOUT ROWID;
        CREATE TABLE templates (
            ntid integer NOT NULL,
            ord integer NOT NULL,
            name text NOT NULL COLLATE unicase,
            mtime_secs integer NOT NULL,
            usn integer NOT NULL,
            config blob NOT NULL,
            PRIMARY KEY (ntid, ord)
        ) WITHOUT ROWID;
        CREATE TABLE tags (
            tag text NOT NULL PRIMARY KEY COLLATE unicase,
            usn integer NOT NULL,
            collapsed boolean NOT NULL,
            config blob NULL
        ) WITHOUT ROWID;
        CREATE INDEX ix_notes_usn ON notes (usn);
        CREATE INDEX ix_notes_csum ON notes (csum);
        CREATE INDEX idx_notes_mid ON notes (mid);
        CREATE INDEX ix_cards_usn ON cards (usn);
        CREATE INDEX ix_cards_nid ON cards (nid);
        CREATE INDEX ix_cards_sched ON cards (did, queue, due);
        CREATE INDEX idx_cards_odid ON cards (odid) WHERE odid != 0;
        CREATE INDEX ix_revlog_usn ON revlog (usn);
        CREATE INDEX ix_revlog_cid ON revlog (cid);
        CREATE INDEX idx_notetypes_usn ON notetypes (usn);
        CREATE UNIQUE INDEX idx_notetypes_name ON notetypes (name);
        CREATE UNIQUE INDEX idx_fields_name_ntid ON fields (name, ntid);
        CREATE INDEX idx_templates_usn ON templates (usn);
        CREATE UNIQUE INDEX idx_templates_name_ntid ON templates (name, ntid);
        CREATE UNIQUE INDEX idx_decks_name ON decks (name);";

/// Initializes Anki's native Schema 18 SQLite tables and indexes.
fn init_schema18(conn: &Connection) -> Result<(), rusqlite::Error> {
    conn.execute_batch(SCHEMA18_DDL)
}
