//! `AnkiConnect` v6 synchronous HTTP client and incremental sync engine.

use std::collections::{BTreeMap, BTreeSet};

use abrufen_apkg::{CompiledNote, canonical_models, compose_stylesheet};
use abrufen_render::BundledMedia;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;

const MULTI_BATCH_SIZE: usize = 100;

/// Controls whether sync mutates Anki or only computes a dry-run diff plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SyncMode {
    /// Apply creates, updates, and media uploads to Anki.
    #[default]
    Apply,
    /// Compute the plan without mutating Anki.
    DryRun,
}

/// Controls handling of orphaned notes present in Anki but absent from the compiled tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PrunePolicy {
    /// Report orphans without deleting them.
    #[default]
    KeepOrphans,
    /// Delete orphaned notes from Anki.
    PruneOrphans,
}

/// Controls whether orphan detection runs across synced decks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OrphanScan {
    /// Scan synced decks for notes absent from the compiled set (full sync).
    #[default]
    Enabled,
    /// Skip orphan scanning (used during selective `--topic` / `--filter` syncs).
    Skipped,
}

/// Errors returned during `AnkiConnect` communication.
#[derive(Debug, Error)]
pub enum SyncError {
    /// HTTP transport error.
    #[error("AnkiConnect HTTP request to '{url}' failed: {message}")]
    Http {
        /// Target `AnkiConnect` URL.
        url: String,
        /// Underlying error string.
        message: String,
    },
    /// `AnkiConnect` returned a protocol-level error payload.
    #[error("AnkiConnect action '{action}' returned error: {message}")]
    Api {
        /// Invoked `AnkiConnect` action name.
        action: String,
        /// Error message returned by Anki.
        message: String,
    },
    /// JSON decoding error.
    #[error("failed to decode AnkiConnect response: {0}")]
    Decode(#[from] serde_json::Error),
}

/// Summary report emitted by [`sync_notes`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct SyncReport {
    /// Schema version for JSON output (`1`).
    pub schema_version: u32,
    /// Whether this run was a dry run.
    pub dry_run: bool,
    /// Number of decks ensured.
    pub decks_ensured: usize,
    /// Number of missing fields added to existing note types via `modelFieldAdd`.
    pub fields_added: usize,
    /// Number of decks assigned a configured Anki options preset via `setDeckConfigId`.
    pub deck_presets_applied: usize,
    /// Number of notes created.
    pub notes_created: usize,
    /// Number of notes updated in place.
    pub notes_updated: usize,
    /// Number of orphaned notes detected in Anki.
    pub notes_orphaned: usize,
    /// Number of orphaned notes deleted (`--prune`).
    pub notes_pruned: usize,
    /// Number of media files uploaded.
    pub media_uploaded: usize,
}

/// Configuration for an `AnkiConnect` sync operation.
#[derive(Debug, Clone)]
pub struct SyncConfig {
    /// `AnkiConnect` endpoint URL (default `http://127.0.0.1:8765`).
    pub url: String,
    /// Optional API key read from `ABRUFEN_ANKICONNECT_KEY`.
    pub api_key: Option<String>,
    /// Dry-run or apply mode.
    pub mode: SyncMode,
    /// Orphan pruning policy.
    pub prune: PrunePolicy,
    /// Whether to scan synced decks for orphaned notes.
    pub orphan_scan: OrphanScan,
    /// Optional custom theme CSS appended to the Bento Grid stylesheet.
    pub custom_css: Option<String>,
    /// Mapping of `deck_name -> anki_options_preset` name to apply via `setDeckConfigId`.
    pub deck_options_presets: BTreeMap<String, String>,
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            url: "http://127.0.0.1:8765".to_owned(),
            api_key: None,
            mode: SyncMode::Apply,
            prune: PrunePolicy::KeepOrphans,
            orphan_scan: OrphanScan::Enabled,
            custom_css: None,
            deck_options_presets: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct AnkiResponse {
    result: Option<Value>,
    error: Option<String>,
}

/// Syncs compiled notes and media to a running Anki Desktop instance via `AnkiConnect` v6.
#[expect(
    clippy::too_many_lines,
    reason = "orchestrates batched deck, model, note upsert, orphan prune, and media sync"
)]
pub fn sync_notes(
    config: &SyncConfig,
    notes: &[CompiledNote],
    media: &BTreeMap<String, BundledMedia>,
) -> Result<SyncReport, SyncError> {
    let mut report = SyncReport {
        schema_version: 1,
        dry_run: config.mode == SyncMode::DryRun,
        ..SyncReport::default()
    };

    let mut decks: Vec<&str> = notes.iter().map(|n| n.deck_name.as_str()).collect();
    decks.sort_unstable();
    decks.dedup();

    if config.orphan_scan == OrphanScan::Skipped && config.prune == PrunePolicy::PruneOrphans {
        return Err(SyncError::Api {
            action: "sync".to_owned(),
            message: "cannot prune orphans when orphan_scan is Skipped (selective sync)".to_owned(),
        });
    }

    if config.mode == SyncMode::DryRun {
        report.decks_ensured = decks.len();
        report.deck_presets_applied = config.deck_options_presets.len();
        report.notes_created = notes.len();
        report.media_uploaded = media.len();
        return Ok(report);
    }

    let trimmed_url = config.url.trim_start();
    if trimmed_url
        .get(..8)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("https://"))
    {
        return Err(SyncError::Http {
            url: config.url.clone(),
            message: "HTTPS is not supported for AnkiConnect sync; use a local HTTP endpoint (e.g. http://127.0.0.1:8765)".to_owned(),
        });
    }

    let agent = ureq::Agent::new_with_defaults();

    // 1. Ensure decks exist (batched via `multi`)
    if !decks.is_empty() {
        let deck_actions: Vec<Value> = decks
            .iter()
            .map(|deck| action_obj("createDeck", &json!({ "deck": deck })))
            .collect();
        invoke_multi(&agent, config, &deck_actions)?;
    }
    report.decks_ensured = decks.len();

    // 1b. Apply configured Anki deck options presets (build.anki_options_preset)
    if !config.deck_options_presets.is_empty() {
        report.deck_presets_applied = apply_deck_options_presets(&agent, config)?;
    }

    // 2. Ensure canonical note types exist, upgrade missing fields, and update templates + CSS
    report.fields_added = ensure_canonical_models(&agent, config)?;

    // 3. Batched lookup of existing notes by AbrufenKey (Field 0)
    let models_by_name: BTreeMap<&str, &[&str]> = canonical_models()
        .into_iter()
        .map(|m| (m.name, m.fields))
        .collect();

    let find_actions: Vec<Value> = notes
        .iter()
        .map(|note| {
            let query = format!("\"AbrufenKey:{}\"", escape_anki_query(&note.canonical_key));
            action_obj("findNotes", &json!({ "query": query }))
        })
        .collect();
    let find_results = invoke_multi(&agent, config, &find_actions)?;

    let mut mutation_actions: Vec<Value> = Vec::new();
    for (note, found_val) in notes.iter().zip(find_results) {
        let found: Vec<i64> = serde_json::from_value(found_val)?;
        let fields_map = build_fields_map(note, &models_by_name);

        if let Some(&existing_id) = found.first() {
            mutation_actions.push(action_obj(
                "updateNoteFields",
                &json!({ "note": { "id": existing_id, "fields": fields_map } }),
            ));
            mutation_actions.push(action_obj(
                "updateNoteTags",
                &json!({ "note": existing_id, "tags": note.tags }),
            ));
            report.notes_updated += 1;
        } else {
            mutation_actions.push(action_obj(
                "addNote",
                &json!({
                    "note": {
                        "deckName": note.deck_name,
                        "modelName": note.model_name,
                        "fields": fields_map,
                        "tags": note.tags
                    }
                }),
            ));
            report.notes_created += 1;
        }
    }
    if !mutation_actions.is_empty() {
        invoke_multi(&agent, config, &mutation_actions)?;
    }

    // 4. Detect (and optionally prune) orphaned notes in synced decks
    if config.orphan_scan == OrphanScan::Enabled {
        let active_keys: BTreeSet<&str> = notes.iter().map(|n| n.canonical_key.as_str()).collect();
        let orphan_ids = find_orphan_note_ids(&agent, config, &decks, &active_keys)?;
        report.notes_orphaned = orphan_ids.len();
        if config.prune == PrunePolicy::PruneOrphans && !orphan_ids.is_empty() {
            invoke(
                &agent,
                config,
                "deleteNotes",
                &json!({ "notes": orphan_ids }),
            )?;
            report.notes_pruned = orphan_ids.len();
        }
    }

    // 5. Upload only missing media assets
    if !media.is_empty() {
        let existing_media: BTreeSet<String> = serde_json::from_value::<Vec<String>>(invoke(
            &agent,
            config,
            "getMediaFilesNames",
            &json!({ "pattern": "abrufen_*" }),
        )?)?
        .into_iter()
        .collect();

        for asset in media.values() {
            if existing_media.contains(&asset.anki_filename) {
                continue;
            }
            let encoded = base64_encode(&asset.bytes);
            invoke(
                &agent,
                config,
                "storeMediaFile",
                &json!({
                    "filename": asset.anki_filename,
                    "data": encoded
                }),
            )?;
            report.media_uploaded += 1;
        }
    }

    Ok(report)
}

fn build_fields_map(
    note: &CompiledNote,
    models_by_name: &BTreeMap<&str, &[&str]>,
) -> serde_json::Map<String, Value> {
    let mut fields_map = serde_json::Map::new();
    if let Some(field_names) = models_by_name.get(note.model_name.as_str()) {
        for (name, val) in field_names.iter().zip(note.fields.iter()) {
            fields_map.insert((*name).to_owned(), Value::String(val.clone()));
        }
    } else if let Some(custom_names) = &note.custom_field_names {
        for (name, val) in custom_names.iter().zip(note.fields.iter()) {
            fields_map.insert(name.clone(), Value::String(val.clone()));
        }
    }
    fields_map
}

fn find_orphan_note_ids(
    agent: &ureq::Agent,
    config: &SyncConfig,
    decks: &[&str],
    active_keys: &BTreeSet<&str>,
) -> Result<Vec<i64>, SyncError> {
    if decks.is_empty() {
        return Ok(Vec::new());
    }
    let deck_queries: Vec<Value> = decks
        .iter()
        .map(|d| {
            let query = format!("\"deck:{}\" \"AbrufenKey:*\"", escape_anki_query(d));
            action_obj("findNotes", &json!({ "query": query }))
        })
        .collect();
    let per_deck = invoke_multi(agent, config, &deck_queries)?;
    let mut candidate_ids: BTreeSet<i64> = BTreeSet::new();
    for val in per_deck {
        let ids: Vec<i64> = serde_json::from_value(val)?;
        candidate_ids.extend(ids);
    }
    if candidate_ids.is_empty() {
        return Ok(Vec::new());
    }

    let id_vec: Vec<i64> = candidate_ids.into_iter().collect();
    let infos_val = invoke(agent, config, "notesInfo", &json!({ "notes": id_vec }))?;
    let infos: Vec<Value> = serde_json::from_value(infos_val)?;

    let mut orphans = Vec::new();
    for info in infos {
        let Some(nid) = info.get("noteId").and_then(Value::as_i64) else {
            continue;
        };
        let key = info
            .pointer("/fields/AbrufenKey/value")
            .and_then(Value::as_str)
            .unwrap_or("");
        if !key.is_empty() && !active_keys.contains(key) {
            orphans.push(nid);
        }
    }
    Ok(orphans)
}

/// Resolves configured Anki deck options preset names via `deckNames` + `getDeckConfig`
/// and assigns them with `setDeckConfigId`.
fn apply_deck_options_presets(
    agent: &ureq::Agent,
    config: &SyncConfig,
) -> Result<usize, SyncError> {
    let all_decks: Vec<String> =
        serde_json::from_value(invoke(agent, config, "deckNames", &json!({}))?)?;
    let mut preset_ids: BTreeMap<String, i64> = BTreeMap::new();

    if !all_decks.is_empty() {
        let cfg_actions: Vec<Value> = all_decks
            .iter()
            .map(|deck| action_obj("getDeckConfig", &json!({ "deck": deck })))
            .collect();
        for val in invoke_multi(agent, config, &cfg_actions)? {
            if let (Some(name), Some(id)) = (
                val.get("name").and_then(Value::as_str),
                val.get("id").and_then(Value::as_i64),
            ) {
                preset_ids.insert(name.to_owned(), id);
            }
        }
    }

    let mut grouped_by_id: BTreeMap<i64, Vec<&str>> = BTreeMap::new();
    for (deck, preset_name) in &config.deck_options_presets {
        let Some(&config_id) = preset_ids.get(preset_name) else {
            let discovered: Vec<&str> = preset_ids.keys().map(String::as_str).collect();
            return Err(SyncError::Api {
                action: "setDeckConfigId".to_owned(),
                message: format!(
                    "deck options preset '{preset_name}' (for deck '{deck}') was not found;                      AnkiConnect v6 only discovers presets assigned to at least one existing deck                      (discovered: {discovered:?})"
                ),
            });
        };
        grouped_by_id
            .entry(config_id)
            .or_default()
            .push(deck.as_str());
    }

    let mut applied = 0usize;
    for (config_id, target_decks) in grouped_by_id {
        let ok = invoke(
            agent,
            config,
            "setDeckConfigId",
            &json!({ "decks": target_decks, "configId": config_id }),
        )?;
        if ok.as_bool() != Some(true) {
            return Err(SyncError::Api {
                action: "setDeckConfigId".to_owned(),
                message: format!(
                    "AnkiConnect returned {ok} applying configId {config_id} to decks {target_decks:?}"
                ),
            });
        }
        applied += target_decks.len();
    }
    Ok(applied)
}

fn ensure_canonical_models(agent: &ureq::Agent, config: &SyncConfig) -> Result<usize, SyncError> {
    let full_css = compose_stylesheet(config.custom_css.as_deref());
    let existing_models: Vec<String> =
        serde_json::from_value(invoke(agent, config, "modelNames", &json!({}))?)?;
    let mut fields_added = 0usize;

    for model in canonical_models() {
        if existing_models.iter().any(|m| m == model.name) {
            // Gracefully add any new canonical fields before updating templates or notes.
            let existing_fields: Vec<String> = serde_json::from_value(invoke(
                agent,
                config,
                "modelFieldNames",
                &json!({ "modelName": model.name }),
            )?)?;
            let mut current_len = existing_fields.len();
            for (idx, field_name) in model.fields.iter().enumerate() {
                if !existing_fields.iter().any(|f| f == field_name) {
                    let params = if idx < current_len {
                        json!({
                            "modelName": model.name,
                            "fieldName": field_name,
                            "index": idx
                        })
                    } else {
                        json!({
                            "modelName": model.name,
                            "fieldName": field_name
                        })
                    };
                    invoke(agent, config, "modelFieldAdd", &params)?;
                    current_len += 1;
                    fields_added += 1;
                }
            }

            let mut tmpl_map = serde_json::Map::new();
            for (name, qfmt, afmt) in &model.templates {
                tmpl_map.insert((*name).to_owned(), json!({ "Front": qfmt, "Back": afmt }));
            }
            invoke(
                agent,
                config,
                "updateModelTemplates",
                &json!({
                    "model": {
                        "name": model.name,
                        "templates": tmpl_map
                    }
                }),
            )?;
            invoke(
                agent,
                config,
                "updateModelStyling",
                &json!({
                    "model": {
                        "name": model.name,
                        "css": full_css
                    }
                }),
            )?;
        } else {
            let templates: Vec<Value> = model
                .templates
                .iter()
                .map(|(name, qfmt, afmt)| json!({ "Name": name, "Front": qfmt, "Back": afmt }))
                .collect();
            invoke(
                agent,
                config,
                "createModel",
                &json!({
                    "modelName": model.name,
                    "inOrderFields": model.fields,
                    "css": full_css,
                    "isCloze": model.model_type == 1,
                    "cardTemplates": templates
                }),
            )?;
        }
    }
    Ok(fields_added)
}

fn action_obj(action: &str, params: &Value) -> Value {
    json!({
        "action": action,
        "version": 6,
        "params": params
    })
}

fn invoke_multi(
    agent: &ureq::Agent,
    config: &SyncConfig,
    actions: &[Value],
) -> Result<Vec<Value>, SyncError> {
    let mut results = Vec::with_capacity(actions.len());
    for chunk in actions.chunks(MULTI_BATCH_SIZE) {
        let raw = invoke(agent, config, "multi", &json!({ "actions": chunk }))?;
        let items: Vec<Value> = serde_json::from_value(raw)?;
        for item in items {
            if let Some(obj) = item.as_object()
                && obj.contains_key("error")
                && obj.contains_key("result")
            {
                if let Some(err_msg) = obj.get("error").and_then(Value::as_str) {
                    return Err(SyncError::Api {
                        action: "multi".to_owned(),
                        message: err_msg.to_owned(),
                    });
                }
                results.push(obj.get("result").cloned().unwrap_or(Value::Null));
            } else {
                results.push(item);
            }
        }
    }
    Ok(results)
}

fn invoke(
    agent: &ureq::Agent,
    config: &SyncConfig,
    action: &str,
    params: &Value,
) -> Result<Value, SyncError> {
    let mut payload = json!({
        "action": action,
        "version": 6,
        "params": params
    });
    if let Some(key) = &config.api_key
        && let Some(obj) = payload.as_object_mut()
    {
        obj.insert("key".to_owned(), Value::String(key.clone()));
    }

    let mut resp = agent
        .post(&config.url)
        .send_json(&payload)
        .map_err(|err| SyncError::Http {
            url: config.url.clone(),
            message: err.to_string(),
        })?;
    let body: AnkiResponse = resp.body_mut().read_json().map_err(|err| SyncError::Http {
        url: config.url.clone(),
        message: err.to_string(),
    })?;
    if let Some(err_msg) = body.error {
        return Err(SyncError::Api {
            action: action.to_owned(),
            message: err_msg,
        });
    }
    Ok(body.result.unwrap_or(Value::Null))
}

fn escape_anki_query(raw: &str) -> String {
    raw.replace('\\', "\\\\").replace('"', "\\\"")
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).copied().map_or(0, u32::from);
        let b2 = chunk.get(2).copied().map_or(0, u32::from);
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex};
    use std::thread;

    use super::*;

    fn read_http_json(stream: &mut TcpStream) -> Option<Value> {
        let mut reader = BufReader::new(stream);
        let mut content_length = 0usize;
        let mut line = String::new();
        loop {
            line.clear();
            let n = reader.read_line(&mut line).ok()?;
            if n == 0 {
                return None;
            }
            if line == "\r\n" || line == "\n" {
                break;
            }
            if let Some((k, v)) = line.split_once(':')
                && k.trim().eq_ignore_ascii_case("content-length")
            {
                content_length = v.trim().parse().unwrap_or(0);
            }
        }
        let mut body = vec![0u8; content_length];
        reader.read_exact(&mut body).ok()?;
        serde_json::from_slice(&body).ok()
    }

    fn write_http_json(stream: &mut TcpStream, result: &Value) {
        let resp_body =
            serde_json::to_string(&json!({ "result": result, "error": null })).expect("serialize");
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
            resp_body.len()
        );
        let _ = stream.write_all(resp.as_bytes());
    }

    #[test]
    fn dry_run_computes_counts_without_network() {
        let note = CompiledNote {
            canonical_key: "go.goroutines::core".to_owned(),
            deck_name: "Go::Goroutines".to_owned(),
            model_name: "Abrufen::Basic".to_owned(),
            model_id: 1_000_000_001,
            fields: vec!["go.goroutines::core".to_owned()],
            tags: vec!["go".to_owned()],
            card_count: 1,
            card_ordinals: vec![0],
            custom_field_names: None,
            suspended: false,
        };
        let cfg = SyncConfig {
            mode: SyncMode::DryRun,
            ..SyncConfig::default()
        };
        let report = sync_notes(&cfg, &[note], &BTreeMap::new()).expect("dry run");
        assert!(report.dry_run);
        assert_eq!(report.notes_created, 1);
        assert_eq!(report.decks_ensured, 1);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "end-to-end mock AnkiConnect protocol test"
    )]
    fn sync_applies_custom_css_updates_templates_tags_prunes_orphans_and_skips_existing_media() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let addr = listener.local_addr().expect("local addr");
        let received: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
        let received_clone = Arc::clone(&received);

        let handle = thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let Some(parsed) = read_http_json(&mut stream) else {
                    break;
                };
                let action = parsed["action"].as_str().unwrap_or("").to_owned();
                received_clone.lock().expect("lock").push(parsed.clone());

                let dispatch = |act: &str, params: &Value| -> Value {
                    match act {
                        "modelNames" => json!(["Abrufen::Basic"]),
                        "modelFieldNames" => json!([
                            "AbrufenKey",
                            "TopicHeader",
                            "Front",
                            "Back",
                            "Media",
                            "Hint",
                            "Extra",
                            "Sources",
                            "Related"
                        ]),
                        "findNotes" => {
                            let q = params["query"].as_str().unwrap_or("");
                            if q.contains("existing") {
                                json!([101])
                            } else if q.contains("AbrufenKey:*") {
                                json!([101, 999])
                            } else {
                                json!([])
                            }
                        }
                        "notesInfo" => json!([
                            { "noteId": 101, "fields": { "AbrufenKey": { "value": "go.goroutines::existing" } } },
                            { "noteId": 999, "fields": { "AbrufenKey": { "value": "go.goroutines::orphan" } } }
                        ]),
                        "getMediaFilesNames" => json!(["abrufen_existing.png"]),
                        _ => json!(null),
                    }
                };

                let result_val = if action == "multi" {
                    let sub = parsed["params"]["actions"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                    let sub_res: Vec<Value> = sub
                        .iter()
                        .map(|s| {
                            let sub_act = s["action"].as_str().unwrap_or("");
                            json!({ "result": dispatch(sub_act, &s["params"]), "error": null })
                        })
                        .collect();
                    Value::Array(sub_res)
                } else {
                    dispatch(&action, &parsed["params"])
                };

                write_http_json(&mut stream, &result_val);
                if action == "storeMediaFile" {
                    break;
                }
            }
        });

        let notes = vec![
            CompiledNote {
                canonical_key: "go.goroutines::existing".to_owned(),
                deck_name: "Go::Goroutines".to_owned(),
                model_name: "Abrufen::Basic".to_owned(),
                model_id: 1_000_000_001,
                fields: vec!["go.goroutines::existing".to_owned()],
                tags: vec!["go".to_owned()],
                card_count: 1,
                card_ordinals: vec![0],
                custom_field_names: None,
                suspended: false,
            },
            CompiledNote {
                canonical_key: "go.goroutines::new".to_owned(),
                deck_name: "Go::Goroutines".to_owned(),
                model_name: "Abrufen::Basic".to_owned(),
                model_id: 1_000_000_001,
                fields: vec!["go.goroutines::new".to_owned()],
                tags: vec!["go".to_owned()],
                card_count: 1,
                card_ordinals: vec![0],
                custom_field_names: None,
                suspended: false,
            },
        ];

        let mut media = BTreeMap::new();
        media.insert(
            "abrufen_existing.png".to_owned(),
            BundledMedia {
                anki_filename: "abrufen_existing.png".to_owned(),
                bytes: b"already-there".to_vec(),
            },
        );
        media.insert(
            "abrufen_new.png".to_owned(),
            BundledMedia {
                anki_filename: "abrufen_new.png".to_owned(),
                bytes: b"new-bytes".to_vec(),
            },
        );

        let cfg = SyncConfig {
            url: format!("http://{addr}"),
            prune: PrunePolicy::PruneOrphans,
            custom_css: Some(":root { --ab-accent: #123456; }".to_owned()),
            ..SyncConfig::default()
        };
        let report = sync_notes(&cfg, &notes, &media).expect("sync");
        handle.join().expect("server thread");

        assert_eq!(report.notes_created, 1);
        assert_eq!(report.notes_updated, 1);
        assert_eq!(report.notes_orphaned, 1);
        assert_eq!(report.notes_pruned, 1);
        assert_eq!(report.media_uploaded, 1);

        let calls = received.lock().expect("lock");
        assert!(calls.iter().any(|c| c["action"] == "updateModelTemplates"));
        let updated = calls
            .iter()
            .find(|c| c["action"] == "updateModelStyling")
            .expect("updateModelStyling called for existing model");
        let updated_css = updated["params"]["model"]["css"]
            .as_str()
            .expect("updated css string");
        assert!(updated_css.contains("ab-bento"));
        assert!(updated_css.contains("--ab-accent: #123456"));

        let created = calls
            .iter()
            .find(|c| c["action"] == "createModel")
            .expect("createModel called for missing models");
        let created_css = created["params"]["css"].as_str().expect("created css");
        assert!(created_css.contains("ab-bento"));
        assert!(created_css.contains("--ab-accent: #123456"));

        let deleted = calls
            .iter()
            .find(|c| c["action"] == "deleteNotes")
            .expect("deleteNotes called for orphan");
        assert_eq!(deleted["params"]["notes"], json!([999]));
    }

    #[test]
    fn sync_rejects_https_urls_with_clear_error() {
        let cfg = SyncConfig {
            url: "https://anki.example.com:8765".to_owned(),
            ..SyncConfig::default()
        };
        let err = sync_notes(&cfg, &[], &BTreeMap::new())
            .expect_err("HTTPS endpoint should return actionable error");
        let msg = err.to_string();
        assert!(msg.contains("HTTPS is not supported"), "unexpected: {msg}");
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "end-to-end mock AnkiConnect protocol test"
    )]
    fn sync_upgrades_missing_model_fields_and_applies_deck_options_preset() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let addr = listener.local_addr().expect("local addr");
        let actions_seen: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let actions_clone = Arc::clone(&actions_seen);

        let handle = thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let Some(parsed) = read_http_json(&mut stream) else {
                    break;
                };
                let action = parsed["action"].as_str().unwrap_or("").to_owned();
                actions_clone.lock().expect("lock").push(action.clone());

                let dispatch = |act: &str, params: &Value| -> Value {
                    match act {
                        "deckNames" => json!(["Default", "LeetCode::Arrays"]),
                        "getDeckConfig" => {
                            if params["deck"] == "Default" {
                                json!({ "id": 1, "name": "Default" })
                            } else {
                                json!({ "id": 42, "name": "InterviewFSRS" })
                            }
                        }
                        "setDeckConfigId" => json!(true),
                        "modelNames" => json!(["Abrufen::LeetCode"]),
                        // Simulate older Abrufen::LeetCode missing ProblemStatement
                        "modelFieldNames" => json!([
                            "AbrufenKey",
                            "TopicHeader",
                            "FacetLabel",
                            "ProblemHeader",
                            "FacetPrompt",
                            "IOExamples",
                            "Intuition",
                            "Patterns",
                            "ApproachesHtml",
                            "EdgeCases",
                            "Pitfalls",
                            "FollowUps",
                            "Hint",
                            "Extra",
                            "Sources",
                            "Related"
                        ]),
                        "findNotes" => json!([]),
                        _ => json!(null),
                    }
                };

                let result_val = if action == "multi" {
                    let sub = parsed["params"]["actions"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                    Value::Array(
                        sub.iter()
                            .map(|item| {
                                let sub_act = item["action"].as_str().unwrap_or("");
                                json!({ "result": dispatch(sub_act, &item["params"]), "error": null })
                            })
                            .collect(),
                    )
                } else {
                    dispatch(&action, &parsed["params"])
                };

                write_http_json(&mut stream, &result_val);
                // Last action when orphan_scan is Skipped and media is empty is the addNote multi batch.
                if action == "multi"
                    && parsed["params"]["actions"]
                        .as_array()
                        .is_some_and(|a| a.first().is_some_and(|x| x["action"] == "addNote"))
                {
                    break;
                }
            }
        });

        let note = CompiledNote {
            canonical_key: "lc.0001::core::intuition".to_owned(),
            deck_name: "LeetCode::Arrays".to_owned(),
            model_name: "Abrufen::LeetCode".to_owned(),
            model_id: 1_000_000_002,
            fields: vec!["lc.0001::core::intuition".to_owned()],
            tags: vec!["dsa".to_owned()],
            card_count: 1,
            card_ordinals: vec![0],
            custom_field_names: None,
            suspended: false,
        };
        let mut presets = BTreeMap::new();
        presets.insert("LeetCode::Arrays".to_owned(), "InterviewFSRS".to_owned());
        let cfg = SyncConfig {
            url: format!("http://{addr}"),
            orphan_scan: OrphanScan::Skipped,
            deck_options_presets: presets,
            ..SyncConfig::default()
        };
        let report = sync_notes(&cfg, &[note], &BTreeMap::new()).expect("sync ok");
        handle.join().expect("server thread");

        assert_eq!(report.fields_added, 1);
        assert_eq!(report.deck_presets_applied, 1);
        assert_eq!(report.notes_orphaned, 0);

        let log = actions_seen.lock().expect("lock");
        let add_pos = log
            .iter()
            .position(|a| a == "modelFieldAdd")
            .expect("modelFieldAdd");
        let tmpl_pos = log
            .iter()
            .position(|a| a == "updateModelTemplates")
            .expect("updateModelTemplates");
        assert!(
            add_pos < tmpl_pos,
            "modelFieldAdd must precede updateModelTemplates"
        );
        assert!(log.iter().any(|a| a == "setDeckConfigId"));
    }

    #[test]
    fn sync_rejects_prune_when_orphan_scan_is_skipped() {
        let cfg = SyncConfig {
            prune: PrunePolicy::PruneOrphans,
            orphan_scan: OrphanScan::Skipped,
            ..SyncConfig::default()
        };
        let err = sync_notes(&cfg, &[], &BTreeMap::new()).unwrap_err();
        assert!(matches!(err, SyncError::Api { .. }));
    }
}
