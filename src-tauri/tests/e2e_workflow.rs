//! Full end-to-end backend workflow test against an isolated temporary vault.
//!
//! Exercises core lifecycle, notes/search/links/tags, trash/health checks, attachments,
//! sync rules, note-ID repair, external IO, batch sync, chunked HTTP attachment transport,
//! and vault lifecycle reset/deletion without touching any real user vault.

use desktop_lib::attachments;
use desktop_lib::db::Database;
use desktop_lib::external_io;
use desktop_lib::index;
use desktop_lib::note_id_sync::{self, SwapNoteIdEntry};
use desktop_lib::notefile;
use desktop_lib::sync_batches::{
    self, DeleteFileItem, DownloadAttachmentRequest, MaterializeNoteItem, UploadAttachmentRequest,
};
use desktop_lib::sync_rules;
use desktop_lib::trash;
use desktop_lib::vault_lifecycle;
use desktop_lib::yjs;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use tempfile::TempDir;

fn build_g1_frame(header_json: &[u8], chunks: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + header_json.len());
    out.extend_from_slice(&(header_json.len() as u32).to_le_bytes());
    out.extend_from_slice(header_json);
    for chunk in chunks {
        out.extend_from_slice(chunk);
    }
    out
}

#[test]
fn full_vault_end_to_end_workflow() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    let external = TempDir::new().unwrap();

    // 1. Open vault DB & initial index
    let mut db = Database::open_vault(root).unwrap();
    assert_eq!(index::index_vault(&mut db, root).unwrap(), 0);

    // 2. Create notes, verify read, FTS5 search, tags, links, backlinks, titles
    let alpha = index::create_note(&mut db, root, "notes", "alpha").unwrap();
    let beta = index::create_note(&mut db, root, "notes", "beta").unwrap();
    assert_eq!(alpha.path, "notes/alpha.md");
    assert_eq!(beta.path, "notes/beta.md");

    index::write_note(
        &mut db,
        root,
        "notes/alpha.md",
        "---\ntags:\n  - core\n  - e2e\n---\n# Alpha\n\nSee [[beta]] for details.\n",
        None,
        None,
    )
    .unwrap();
    index::write_note(
        &mut db,
        root,
        "notes/beta.md",
        "# Beta\n\nQuantum architecture overview.\n",
        None,
        None,
    )
    .unwrap();

    let alpha_text = index::read_note(root, "notes/alpha.md").unwrap();
    assert!(alpha_text.contains("[[beta]]"));
    assert_eq!(index::search_notes(&db, "Quantum").unwrap().len(), 1);
    assert!(index::list_tags(&db).unwrap().contains(&"core".to_string()));
    assert!(!index::get_backlinks(&db, &beta.id).unwrap().is_empty());
    assert_eq!(index::list_note_titles(&db).unwrap().len(), 2);

    // 3. Optimistic concurrency write (matching SHA succeeds, stale SHA conflicts)
    let orig_sha = notefile::sha256_hex(alpha_text.as_bytes());
    let updated = alpha_text.replace("for details.", "for end-to-end details.");
    let saved = index::write_note(
        &mut db,
        root,
        "notes/alpha.md",
        &updated,
        Some(&alpha.id),
        Some(&orig_sha),
    )
    .unwrap();
    let saved_sha = saved.sha256.clone().unwrap();
    assert_ne!(saved_sha, orig_sha);
    assert!(index::write_note(
        &mut db,
        root,
        "notes/alpha.md",
        "should fail",
        Some(&alpha.id),
        Some(&orig_sha),
    )
    .is_err());

    // 4. Rename note & verify graph/links still resolve
    index::rename_note(&mut db, root, "notes/beta.md", "notes/beta-renamed.md").unwrap();
    assert!(!root.join("notes/beta.md").exists());
    assert!(root.join("notes/beta-renamed.md").exists());
    let edges = index::graph_edges(&db).unwrap();
    assert!(!edges.is_empty());

    // 5. Trash recovery copy lifecycle & health checks
    let beta_abs = root.join("notes/beta-renamed.md");
    let copy = trash::save_trash_copy(root, "notes/beta-renamed.md", &beta_abs).unwrap();
    assert_eq!(trash::list_trash_copies(root).unwrap().len(), 1);
    assert!(
        trash::read_trash_copy(root, &copy.stamp, "notes/beta-renamed.md")
            .unwrap()
            .contains("Quantum")
    );
    let _checks = trash::run_vault_health_checks(&db, root).unwrap();
    trash::empty_trash(root).unwrap();
    assert!(trash::list_trash_copies(root).unwrap().is_empty());

    // 6. Yjs binary state persistence
    yjs::append_yjs_update(&db, &alpha.id, &[1, 2, 3]).unwrap();
    yjs::save_yjs_snapshot(&mut db, &alpha.id, &[9, 8], &[7], Some(1), Some(1)).unwrap();
    let loaded = yjs::load_yjs_state(&db, &alpha.id).unwrap();
    assert_eq!(loaded.snapshot.as_deref(), Some([9, 8].as_slice()));
    yjs::set_disk_base(&db, &alpha.id, &saved_sha).unwrap();
    assert_eq!(
        yjs::get_disk_base(&db, &alpha.id).unwrap().as_deref(),
        Some(saved_sha.as_str())
    );

    // 7. Attachments binary write/read/stat/list
    let stat =
        attachments::write_binary_file(&db, root, "attachments/sample.bin", b"bin-data").unwrap();
    assert_eq!(stat.size, 8);
    assert!(attachments::binary_exists(root, "attachments/sample.bin").unwrap());
    assert_eq!(
        attachments::read_binary_file(root, "attachments/sample.bin").unwrap(),
        b"bin-data"
    );
    assert!(!attachments::list_binaries(&db, root).unwrap().is_empty());

    // 8. Sync rules, config, types, and .benaiosignore
    sync_rules::set_vault_config(root, "{\"name\":\"e2e\"}\n").unwrap();
    assert_eq!(
        sync_rules::get_vault_config(root).unwrap().as_deref(),
        Some("{\"name\":\"e2e\"}\n")
    );
    sync_rules::write_rules_file(root, "private/\n").unwrap();
    assert_eq!(
        sync_rules::read_rules_file(root).unwrap().as_deref(),
        Some("private/\n")
    );

    // 9. Fail-closed delete_files_batch respecting allowExcluded
    std::fs::create_dir_all(root.join("private")).unwrap();
    std::fs::write(root.join("private/secret.md"), b"hidden").unwrap();
    let del_blocked = sync_batches::delete_files_batch(
        root,
        &mut db,
        &[DeleteFileItem {
            path: "private/secret.md".to_string(),
            doc_id: None,
            if_at_base_of: None,
        }],
        false,
    )
    .unwrap();
    assert!(del_blocked[0]
        .error
        .as_deref()
        .unwrap()
        .starts_with(sync_batches::MSG_PATH_EXCLUDED_BY_RULES));
    let del_allowed = sync_batches::delete_files_batch(
        root,
        &mut db,
        &[DeleteFileItem {
            path: "private/secret.md".to_string(),
            doc_id: None,
            if_at_base_of: None,
        }],
        true,
    )
    .unwrap();
    assert_eq!(del_allowed[0].error, None);
    assert!(!root.join("private/secret.md").exists());

    // 10. materialize_notes_batch (indexOnly = true) & apply_bootstrap_batch (G1 frame)
    let mat = sync_batches::materialize_notes_batch(
        root,
        &mut db,
        &[MaterializeNoteItem {
            rel_path: "notes/alpha.md".to_string(),
            doc_id: Some(alpha.id.clone()),
        }],
        true,
    )
    .unwrap();
    assert_eq!(mat[0].error, None);

    let boot_content = b"# Boot E2E\n";
    let hdr = serde_json::json!({
        "expectedEpoch": 1,
        "entries": [{
            "docId": "boot-e2e",
            "relPath": "notes/boot.md",
            "contentLen": boot_content.len(),
            "snapshotLen": 2,
            "stateVectorLen": 1
        }]
    });
    let frame = build_g1_frame(
        &serde_json::to_vec(&hdr).unwrap(),
        &[boot_content, &[1, 2], &[3]],
    );
    let (_, decoded) = sync_batches::decode_bootstrap_frame(&frame).unwrap();
    assert_eq!(
        sync_batches::apply_bootstrap_batch(root, &mut db, &decoded)
            .unwrap()
            .applied,
        1
    );
    assert!(root.join("notes/boot.md").exists());

    // 11. Local chunked HTTP upload/download attachment with SHA verification
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        // Upload response (drain full head + Content-Length body before responding)
        let (mut s1, _) = listener.accept().unwrap();
        let mut req = Vec::new();
        let mut buf = [0u8; 2048];
        let mut header_end = None;
        let mut content_len = 0usize;
        loop {
            let n = s1.read(&mut buf).unwrap_or(0);
            if n == 0 {
                break;
            }
            req.extend_from_slice(&buf[..n]);
            if header_end.is_none() {
                if let Some(pos) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                    header_end = Some(pos + 4);
                    let head = String::from_utf8_lossy(&req[..pos]);
                    for line in head.lines() {
                        if let Some((k, v)) = line.split_once(':') {
                            if k.trim().eq_ignore_ascii_case("content-length") {
                                content_len = v.trim().parse().unwrap_or(0);
                            }
                        }
                    }
                }
            }
            if let Some(he) = header_end {
                if req.len() >= he + content_len {
                    break;
                }
            }
        }
        s1.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .unwrap();
        let _ = s1.shutdown(std::net::Shutdown::Write);

        // Chunked download response
        let (mut s2, _) = listener.accept().unwrap();
        let _ = s2.read(&mut buf);
        s2.write_all(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nbin\r\n5\r\n-data\r\n0\r\n\r\n",
        )
        .unwrap();
        let _ = s2.shutdown(std::net::Shutdown::Write);
    });
    let up = sync_batches::upload_attachment(
        root,
        &UploadAttachmentRequest {
            rel_path: "attachments/sample.bin".to_string(),
            url: format!("http://127.0.0.1:{port}/up"),
            method: Some("PUT".to_string()),
            headers: HashMap::new(),
            range: None,
            expected_sha256: Some(stat.sha256.clone()),
            expected_size: Some(stat.size),
            expected_epoch: None,
        },
    )
    .unwrap();
    assert_eq!(up.status, 200);
    let dl = sync_batches::download_attachment(
        root,
        &DownloadAttachmentRequest {
            url: format!("http://127.0.0.1:{port}/dl"),
            rel_path: "attachments/downloaded.bin".to_string(),
            headers: HashMap::new(),
            expected_sha256: Some(stat.sha256.clone()),
            tree: false,
            expected_epoch: None,
        },
    )
    .unwrap();
    assert_eq!(dl.bytes_written, 8);
    server.join().unwrap();

    // 12. Note ID swap & excluded_hashes
    let boot_meta = index::get_note_meta(&db, "notes/boot.md").unwrap().unwrap();
    note_id_sync::swap_note_ids(
        &mut db,
        &[
            SwapNoteIdEntry {
                doc_id: boot_meta.id.clone(),
                path: "notes/alpha.md".to_string(),
            },
            SwapNoteIdEntry {
                doc_id: alpha.id.clone(),
                path: "notes/boot.md".to_string(),
            },
        ],
    )
    .unwrap();
    assert!(
        note_id_sync::excluded_hashes(root, &["attachments/sample.bin".to_string()])
            .unwrap()
            .len()
            == 1
    );

    // 13. External IO: read, import, export
    let ext_src = external.path().join("incoming.md");
    std::fs::write(&ext_src, b"# Imported\n").unwrap();
    assert_eq!(
        external_io::read_external_file(&ext_src, None).unwrap(),
        b"# Imported\n"
    );
    let imported =
        external_io::import_paths(root, "notes", &[ext_src.to_string_lossy().to_string()]).unwrap();
    assert_eq!(imported.imported.len(), 1);
    let export_dest = external.path().join("exported.md");
    external_io::export_path(root, "notes/incoming.md", &export_dest).unwrap();
    assert_eq!(std::fs::read(&export_dest).unwrap(), b"# Imported\n");

    // 14. Vault stats, reset local copy (preserves notes), and delete vault
    let stats = vault_lifecycle::vault_stats(&db, root, Some(&[]), None).unwrap();
    assert!(stats["computedAt"].is_number());
    assert_eq!(stats["activity"]["weeks"].as_array().unwrap().len(), 12);
    assert_eq!(stats["activity"]["days"].as_array().unwrap().len(), 371);
    drop(db);
    vault_lifecycle::reset_vault_local_copy(root).unwrap();
    assert!(!root.join(".context").exists());
    assert!(root.join("notes/alpha.md").exists());
    let target_vault = root.join("disposable-vault");
    std::fs::create_dir_all(&target_vault).unwrap();
    vault_lifecycle::delete_vault(&target_vault).unwrap();
    assert!(!target_vault.exists());
}
