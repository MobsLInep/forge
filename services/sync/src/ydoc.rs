//! The collaborative document schema and low-level Yjs helpers.
//!
//! Each project's board is one Yjs document (room `project:<uuid>`). Inside it a
//! single root `Y.Map` named `issues` maps `issueId -> Y.Map` of the issue's
//! *mutable* fields:
//!
//! ```text
//! issues: {
//!   "<uuid>": { title, description, status, priority, assignee_id, order_key }
//! }
//! ```
//!
//! `order_key` is the Phase-1 fractional index (see `services/api/src/order.rs`):
//! reordering rewrites only that one field, and because each drag computes a key
//! *between* two neighbours, two people reordering different cards never clobber
//! each other — concurrent edits to distinct fields/issues merge by Yjs's CRDT
//! rules (last-writer-wins per field).
//!
//! This module never touches the network or the database; it only knows how to
//! read/write the document shape and how to snapshot a live `DocHandler` through
//! its public protocol API.

use hocuspocus_rs::{DocHandler, MSG_SYNC};
use yrs::encoding::read::Read as _;
use yrs::encoding::write::Write as _;
use yrs::updates::decoder::{Decode, DecoderV1};
use yrs::updates::encoder::{Encode, Encoder, EncoderV1};
use yrs::{
    Doc, Map, MapPrelim, MapRef, ReadTxn, StateVector, Transact, TransactionMut, Update, WriteTxn,
};

/// Name of the root map holding all issues.
pub const ISSUES_MAP: &str = "issues";

const VALID_STATUS: [&str; 5] = ["backlog", "todo", "in_progress", "done", "canceled"];
const VALID_PRIORITY: [&str; 5] = ["none", "low", "medium", "high", "urgent"];

/// One issue's mutable fields — the shape shared between the Yjs layer and the
/// relational `issues` row. Strings (not enums) here: enum validity is enforced
/// by the repair hook and the write-through cast.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardIssue {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub status: String,
    pub priority: String,
    pub assignee_id: Option<String>,
    pub order_key: String,
}

/// Build a Yjs v1 update that seeds a fresh document from relational rows. Used
/// the first time a project is opened and no Yjs snapshot exists yet, so the
/// live document starts from the durable record.
pub fn seed_update(issues: &[BoardIssue]) -> Vec<u8> {
    let doc = Doc::new();
    let map = doc.get_or_insert_map(ISSUES_MAP);
    let mut txn = doc.transact_mut();
    for iss in issues {
        write_issue(&map, &mut txn, iss);
    }
    txn.encode_state_as_update_v1(&StateVector::default())
}

fn write_issue(map: &MapRef, txn: &mut TransactionMut, iss: &BoardIssue) {
    let m: MapRef = map.insert(txn, iss.id.as_str(), MapPrelim::default());
    m.insert(txn, "title", iss.title.clone());
    m.insert(txn, "status", iss.status.clone());
    m.insert(txn, "priority", iss.priority.clone());
    m.insert(txn, "order_key", iss.order_key.clone());
    if let Some(d) = &iss.description {
        m.insert(txn, "description", d.clone());
    }
    if let Some(a) = &iss.assignee_id {
        m.insert(txn, "assignee_id", a.clone());
    }
}

/// Read every issue out of a document into plain structs (for write-through).
pub fn read_issues(doc: &Doc) -> Vec<BoardIssue> {
    let map = doc.get_or_insert_map(ISSUES_MAP);
    let txn = doc.transact();
    let mut out = Vec::new();
    for (id, value) in map.iter(&txn) {
        let Ok(m) = value.cast::<MapRef>() else {
            continue;
        };
        let title = m.get_as::<_, String>(&txn, "title").unwrap_or_default();
        let order_key = m.get_as::<_, String>(&txn, "order_key").unwrap_or_default();
        let status = m
            .get_as::<_, String>(&txn, "status")
            .unwrap_or_else(|_| "backlog".to_string());
        let priority = m
            .get_as::<_, String>(&txn, "priority")
            .unwrap_or_else(|_| "none".to_string());
        let description = m.get_as::<_, String>(&txn, "description").ok();
        let assignee_id = m.get_as::<_, String>(&txn, "assignee_id").ok();
        out.push(BoardIssue {
            id: id.to_string(),
            title,
            description,
            status,
            priority,
            assignee_id,
            order_key,
        });
    }
    out
}

/// Application-invariant repair hook (run by `DocHandler` after each update):
/// coerce any out-of-range `status`/`priority` back to a default so the
/// write-through cast to the Postgres enum never fails. Returns the number of
/// repairs (non-zero broadcasts a correcting update to all peers).
pub fn order_repair_hook() -> hocuspocus_rs::UpdateHook {
    std::sync::Arc::new(|txn: &mut TransactionMut| -> usize {
        let issues = txn.get_or_insert_map(ISSUES_MAP);
        let ids: Vec<String> = issues.keys(&*txn).map(|k| k.to_string()).collect();
        let mut repaired = 0usize;
        for id in ids {
            let Some(value) = issues.get(&*txn, &id) else {
                continue;
            };
            let Ok(m) = value.cast::<MapRef>() else {
                continue;
            };
            let status = m.get_as::<_, String>(&*txn, "status").unwrap_or_default();
            if !VALID_STATUS.contains(&status.as_str()) {
                m.insert(txn, "status", "backlog".to_string());
                repaired += 1;
            }
            let priority = m.get_as::<_, String>(&*txn, "priority").unwrap_or_default();
            if !VALID_PRIORITY.contains(&priority.as_str()) {
                m.insert(txn, "priority", "none".to_string());
                repaired += 1;
            }
        }
        repaired
    })
}

/// Reconstruct a `Doc` from a stored Yjs v1 snapshot.
pub fn doc_from_snapshot(state: &[u8]) -> Doc {
    let doc = Doc::new();
    if let Ok(update) = Update::decode_v1(state) {
        let mut txn = doc.transact_mut();
        txn.apply_update(update);
    }
    doc
}

/// Snapshot a live handler's *entire* state through its public protocol API.
///
/// `DocHandler` keeps its `Doc` private and its built-in persistence is sqlite-
/// only, so to get the full state we send it a SyncStep1 carrying an empty state
/// vector and read back the SyncStep2 it produces — that reply is
/// `encode_state_as_update_v1(empty)`, i.e. the whole document.
pub async fn snapshot_handler(handler: &DocHandler) -> Option<Vec<u8>> {
    let msg = sync_step1_empty(&handler.doc_name);
    let responses = handler.handle_message(&msg).await;
    responses.iter().find_map(|r| extract_full_state(r))
}

/// Encode a Hocuspocus-framed `SyncStep1` with an empty state vector.
fn sync_step1_empty(doc_name: &str) -> Vec<u8> {
    let mut sv_enc = EncoderV1::new();
    StateVector::default().encode(&mut sv_enc);
    let sv_bytes = sv_enc.to_vec();

    let mut enc = EncoderV1::new();
    enc.write_var(0u32); // SyncStep1 tag
    enc.write_buf(&sv_bytes);
    let payload = enc.to_vec();

    // Hocuspocus V2 framing: [docName : VarString][msgType : VarUint][payload]
    let mut head = EncoderV1::new();
    head.write_string(doc_name);
    head.write_var(MSG_SYNC as u32);
    let mut msg = head.to_vec();
    msg.extend_from_slice(&payload);
    msg
}

/// Pull the update bytes out of a Hocuspocus-framed `SyncStep2` reply.
fn extract_full_state(resp: &[u8]) -> Option<Vec<u8>> {
    let (rest, _name) = DocHandler::read_and_skip_doc_name(resp)?;
    let mut dec = DecoderV1::from(rest);
    let msg_type: u32 = dec.read_var().ok()?;
    if msg_type as u8 != MSG_SYNC {
        return None;
    }
    let tag: u32 = dec.read_var().ok()?;
    if tag != 1 {
        // not SyncStep2
        return None;
    }
    Some(dec.read_buf().ok()?.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<BoardIssue> {
        vec![
            BoardIssue {
                id: "11111111-1111-1111-1111-111111111111".into(),
                title: "First".into(),
                description: Some("body".into()),
                status: "todo".into(),
                priority: "high".into(),
                assignee_id: None,
                order_key: "a0".into(),
            },
            BoardIssue {
                id: "22222222-2222-2222-2222-222222222222".into(),
                title: "Second".into(),
                description: None,
                status: "backlog".into(),
                priority: "none".into(),
                assignee_id: Some("33333333-3333-3333-3333-333333333333".into()),
                order_key: "a1".into(),
            },
        ]
    }

    #[test]
    fn seed_then_read_round_trips() {
        let issues = sample();
        let update = seed_update(&issues);
        let doc = doc_from_snapshot(&update);
        let mut read = read_issues(&doc);
        read.sort_by(|a, b| a.order_key.cmp(&b.order_key));
        assert_eq!(read, issues);
    }

    #[test]
    fn repair_hook_fixes_invalid_enums() {
        let doc = doc_from_snapshot(&seed_update(&sample()));
        // Corrupt a status value.
        {
            let map = doc.get_or_insert_map(ISSUES_MAP);
            let mut txn = doc.transact_mut();
            let m: MapRef = map
                .get(&txn, "11111111-1111-1111-1111-111111111111")
                .unwrap()
                .cast()
                .unwrap();
            m.insert(&mut txn, "status", "bogus".to_string());
        }
        let hook = order_repair_hook();
        let mut txn = doc.transact_mut();
        let repaired = hook(&mut txn);
        drop(txn);
        assert_eq!(repaired, 1);
        let fixed = read_issues(&doc)
            .into_iter()
            .find(|i| i.id.starts_with("1111"))
            .unwrap();
        assert_eq!(fixed.status, "backlog");
    }
}
