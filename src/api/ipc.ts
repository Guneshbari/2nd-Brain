import { invoke, Channel } from "@tauri-apps/api/core";
import {
  decodeLoadYjsState,
  decodeStateVectorsFrame,
  encodeG1Frame,
  type DecodedYjsState,
  type StateVectorEntry,
} from "./yjsBinary";

/**
 * Typed Tauri IPC Client for 2nd Brain.
 *
 * All command names and argument object keys are recovered from the original
 * frontend bundle (`index-DmslMJJJ.js`, `ipc_signatures.txt`).
 *
 * Where backend return shapes or optional fields have not yet been verified
 * against Phase 3C native handler reconstruction, types are explicitly marked
 * `unknown` or `Record<string, unknown>` rather than invented.
 */

export class ExternalFileTooLarge extends Error {
  bytes: number;
  constructor(bytes: number) {
    super(`file too large: ${bytes}`);
    this.bytes = bytes;
    this.name = "ExternalFileTooLarge";
  }
}

export interface VaultSummary {
  path: string;
  name?: string;
  epoch?: number;
  [key: string]: unknown;
}

export interface NoteSearchResult {
  id: string;
  path: string;
  title?: string | null;
  snip?: string;
  score?: number;
  [key: string]: unknown;
}

export interface TreeEntry {
  id?: string;
  path: string;
  name?: string;
  isDir?: boolean;
  ext?: string;
  mtime?: number | null;
  [key: string]: unknown;
}

export interface AgentInfo {
  id: string;
  name: string;
  available: boolean;
  version?: string | null;
  [key: string]: unknown;
}

export interface DashboardBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

function call<T = unknown>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return invoke<T>(cmd, args);
}

export const ipc = {
  // --- Server & OAuth ---
  getServerUrl: () => call<string | null>("get_server_url"),
  setServerUrl: (url: string | null) => call<void>("set_server_url", { url }),
  googleOauthListen: () => call<unknown>("google_oauth_listen"),
  googleOauthAwait: () => call<unknown>("google_oauth_await"),
  googleOauthReturnToApp: () => call<void>("google_oauth_return_to_app"),

  // --- Keychain & Vault Secrets ---
  keychainGet: (serviceKey: string) => call<string | null>("keychain_get", { serviceKey }),
  keychainSet: (serviceKey: string, value: string) => call<void>("keychain_set", { serviceKey, value }),
  keychainDelete: (serviceKey: string) => call<void>("keychain_delete", { serviceKey }),
  vaultSecretGet: (key: string) => call<string | null>("vault_secret_get", { key }),
  vaultSecretSet: (key: string, value: string) => call<void>("vault_secret_set", { key, value }),
  vaultSecretDelete: (key: string) => call<void>("vault_secret_delete", { key }),

  // --- Vault Lifecycle & Roots ---
  getVaultsRoot: () => call<string | null>("get_vaults_root"),
  pickVaultsRoot: () => call<string | null>("pick_vaults_root"),
  resetVaultsRoot: () => call<void>("reset_vaults_root"),
  listVaultsRootDirs: () => call<string[]>("list_vaults_root_dirs"),
  vaultRootState: (expectedEpoch: number | null = null) =>
    call<unknown>("vault_root_state", { expectedEpoch }),
  getLastVault: () => call<string | null>("get_last_vault"),
  clearLastVault: () => call<void>("clear_last_vault"),
  getRecentVaults: () => call<VaultSummary[]>("get_recent_vaults"),
  removeRecentVault: (path: string) => call<void>("remove_recent_vault", { path }),
  pickVault: () => call<string | null>("pick_vault"),
  openVault: (path: string) => call<VaultSummary>("open_vault", { path }),
  openVaultInRoot: (path: string, create = false) =>
    call<VaultSummary>("open_vault_in_root", { path, create }),
  createVault: (parent: string, name: string) => call<VaultSummary>("create_vault", { parent, name }),
  deleteVault: (path: string) => call<void>("delete_vault", { path }),
  deleteDepartedVault: (path: string, organizationId: string) =>
    call<void>("delete_departed_vault", { path, organizationId }),
  resetVaultLocalCopy: (path: string, expectedEpoch: number | null = null) =>
    call<void>("reset_vault_local_copy", { path, expectedEpoch }),
  peekVaultStamp: (path: string) => call<unknown>("peek_vault_stamp", { path }),
  vaultStats: (liveDocs: unknown[] = [], todayStartMs: number | null = null, expectedEpoch: number | null = null) =>
    call<unknown>("vault_stats", { liveDocs, todayStartMs, expectedEpoch }),
  getVaultConfig: (expectedEpoch: number | null = null) =>
    call<string | null>("get_vault_config", { expectedEpoch }),
  setVaultConfig: (content: string, expectedEpoch: number | null = null) =>
    call<void>("set_vault_config", { content, expectedEpoch }),
  getVaultTypes: (expectedEpoch: number | null = null) =>
    call<string | null>("get_vault_types", { expectedEpoch }),
  setVaultTypes: (content: string, expectedEpoch: number | null = null) =>
    call<void>("set_vault_types", { content, expectedEpoch }),

  // --- Notes & Files ---
  listTree: (expectedEpoch: number | null = null) =>
    call<TreeEntry[]>("list_tree", { expectedEpoch }),
  listChildren: (path: string, expectedEpoch: number | null = null) =>
    call<TreeEntry[]>("list_children", { path, expectedEpoch }),
  listFileRows: () => call<unknown[]>("list_file_rows"),
  listBinaries: (expectedEpoch: number | null = null) =>
    call<unknown[]>("list_binaries", { expectedEpoch }),
  listNoteTitles: (expectedEpoch: number | null = null) =>
    call<unknown[]>("list_note_titles", { expectedEpoch }),
  readNote: (path: string, expectedEpoch: number | null = null) =>
    call<string>("read_note", { path, expectedEpoch }),
  writeNote: (
    path: string,
    content: string,
    expectedEpoch: number | null = null,
    docId: string | null = null,
    expectedSha: string | null = null
  ) => call<unknown>("write_note", { path, content, expectedEpoch, docId, expectedSha }),
  writeNoteIfMissing: (
    path: string,
    content: string,
    expectedEpoch: number | null = null,
    docId: string | null = null
  ) => call<unknown>("write_note_if_missing", { path, content, expectedEpoch, docId }),
  createNote: (parent: string, name: string, expectedEpoch: number | null = null) =>
    call<unknown>("create_note", { parent, name, expectedEpoch }),
  createFolder: (parent: string, name: string, expectedEpoch: number | null = null) =>
    call<unknown>("create_folder", { parent, name, expectedEpoch }),
  ensureFolder: (path: string, expectedEpoch: number | null = null) =>
    call<void>("ensure_folder", { path, expectedEpoch }),
  noteExists: (path: string, expectedEpoch: number | null = null) =>
    call<boolean>("note_exists", { path, expectedEpoch }),
  folderExists: (path: string) => call<boolean>("folder_exists", { path }),
  binaryExists: (relPath: string, expectedEpoch: number | null = null) =>
    call<boolean>("binary_exists", { relPath, expectedEpoch }),
  fileStat: (relPath: string, expectedEpoch: number | null = null) =>
    call<unknown>("file_stat", { relPath, expectedEpoch }),
  renamePath: (
    from: string,
    to: string,
    expectedEpoch: number | null = null,
    allowExcludedTarget = false
  ) => call<unknown>("rename_path", { from, to, expectedEpoch, allowExcludedTarget }),
  deletePath: (path: string, expectedEpoch: number | null = null) =>
    call<void>("delete_path", { path, expectedEpoch }),
  deleteFile: (path: string, expectedEpoch: number | null = null) =>
    call<void>("delete_file", { path, expectedEpoch }),
  deleteFilesBatch: (items: string[], expectedEpoch: number | null = null, allowExcluded = false) =>
    call<unknown>("delete_files_batch", { items, expectedEpoch, allowExcluded }),
  deleteFolderIfEmpty: (path: string, expectedEpoch: number | null = null, allowExcluded = false) =>
    call<boolean>("delete_folder_if_empty", { path, expectedEpoch, allowExcluded }),
  getNoteMeta: (path: string) => call<unknown>("get_note_meta", { path }),
  getFileText: (path: string) => call<string | null>("get_file_text", { path }),
  readBinaryFile: (relPath: string, expectedEpoch: number | null = null): Promise<Uint8Array> =>
    invoke<ArrayBuffer>("read_binary_file", { relPath, expectedEpoch }).then(
      (buf) => new Uint8Array(buf)
    ),
  writeBinaryFile: (
    relPath: string,
    bytes: Uint8Array,
    expectedEpoch: number | null = null
  ): Promise<unknown> =>
    invoke<unknown>("write_binary_file", encodeG1Frame({ relPath, expectedEpoch }, bytes)),
  writeTreeBinary: (
    relPath: string,
    bytes: Uint8Array,
    expectedEpoch: number | null = null
  ): Promise<unknown> =>
    invoke<unknown>("write_tree_binary", encodeG1Frame({ relPath, expectedEpoch }, bytes)),
  readExternalFile: (path: string, maxBytes: number | null = null) =>
    invoke<ArrayBuffer>("read_external_file", { path, maxBytes }).then(
      (buf) => new Uint8Array(buf),
      (err) => {
        const m = /^file too large: (\d+)$/.exec(String(err));
        if (m) {
          throw new ExternalFileTooLarge(Number(m[1]));
        }
        throw err;
      },
    ),
  saveTextFile: (path: string, contents: string) => call<void>("save_text_file", { path, contents }),
  saveFile: (defaultName: string) => call<string | null>("save_file", { defaultName }),
  pickFiles: () => call<string[] | null>("pick_files"),
  pickFolder: () => call<string | null>("pick_folder"),
  importPaths: (dest: string, sources: string[], expectedEpoch: number | null = null) =>
    call<unknown>("import_paths", { dest, sources, expectedEpoch }),
  exportPath: (rel: string, dest: string, expectedEpoch: number | null = null) =>
    call<void>("export_path", { rel, dest, expectedEpoch }),
  uploadAttachment: (args: Record<string, unknown>) => call<unknown>("upload_attachment", args),
  downloadAttachment: (args: Record<string, unknown>) => call<unknown>("download_attachment", args),
  healNoteId: (path: string, docId: string, expectedEpoch: number | null = null) =>
    call<void>("heal_note_id", { path, docId, expectedEpoch }),
  rebindNoteId: (path: string, docId: string, expectedEpoch: number | null = null) =>
    call<void>("rebind_note_id", { path, docId, expectedEpoch }),
  swapNoteIds: (entries: unknown[], expectedEpoch: number | null = null) =>
    call<void>("swap_note_ids", { entries, expectedEpoch }),

  // --- Trash ---
  listTrashCopies: (expectedEpoch: number | null = null) =>
    call<unknown[]>("list_trash_copies", { expectedEpoch }),
  readTrashCopy: (stamp: string, relPath: string, expectedEpoch: number | null = null) =>
    call<string>("read_trash_copy", { stamp, relPath, expectedEpoch }),
  deleteTrashCopy: (stamp: string, relPath: string, expectedEpoch: number | null = null) =>
    call<void>("delete_trash_copy", { stamp, relPath, expectedEpoch }),
  restoreTrashCopy: (stamp: string, relPath: string, expectedEpoch: number | null = null) =>
    call<string>("restore_trash_copy", { stamp, relPath, expectedEpoch }),

  // --- Shared Audit Log ---
  workspaceListAuditLog: (limit = 50, expectedEpoch: number | null = null) =>
    call<unknown[]>("workspace_list_audit_log", { limit, expectedEpoch }),

  // --- Knowledge Workspace Setup ---
  setupGetState: (expectedEpoch: number | null = null) =>
    call<unknown>("setup_get_state", { expectedEpoch }),
  setupSaveState: (setupState: unknown, expectedEpoch: number | null = null) =>
    call<unknown>("setup_save_state", { setupState, expectedEpoch }),
  setupGetGlobalProfile: () => call<unknown>("setup_get_global_profile"),
  setupSaveGlobalProfile: (profile: unknown) =>
    call<unknown>("setup_save_global_profile", { profile }),
  setupPreviewPlan: (setupState: unknown, expectedEpoch: number | null = null) =>
    call<unknown>("setup_preview_plan", { setupState, expectedEpoch }),
  setupApplyPlan: (
    setupState: unknown,
    overwriteExisting = false,
    expectedEpoch: number | null = null
  ) => call<unknown>("setup_apply_plan", { setupState, overwriteExisting, expectedEpoch }),

  // --- Knowledge Health & Optimizer ---
  optimizerRunAudit: (scope: string | null = null, expectedEpoch: number | null = null) =>
    call<unknown>("optimizer_run_audit", { scope, expectedEpoch }),
  optimizerListRuns: (limit = 20, expectedEpoch: number | null = null) =>
    call<unknown[]>("optimizer_list_runs", { limit, expectedEpoch }),
  optimizerApplyFix: (
    relPath: string,
    expectedSha256: string,
    newContent: string,
    framework: string,
    summary: string,
    expectedEpoch: number | null = null
  ) =>
    call<void>("optimizer_apply_fix", {
      relPath,
      expectedSha256,
      newContent,
      framework,
      summary,
      expectedEpoch,
    }),
  optimizerExportHtml: (scope: string | null = null, expectedEpoch: number | null = null) =>
    call<string>("optimizer_export_html", { scope, expectedEpoch }),

  // --- Autonomous Knowledge Operators ---
  operatorList: (expectedEpoch: number | null = null) =>
    call<unknown[]>("operator_list", { expectedEpoch }),
  operatorCreate: (input: unknown, expectedEpoch: number | null = null) =>
    call<unknown>("operator_create", { input, expectedEpoch }),
  operatorSetEnabled: (id: string, enabled: boolean, expectedEpoch: number | null = null) =>
    call<unknown>("operator_set_enabled", { id, enabled, expectedEpoch }),
  operatorDelete: (id: string, expectedEpoch: number | null = null) =>
    call<void>("operator_delete", { id, expectedEpoch }),
  operatorRunNow: (id: string, expectedEpoch: number | null = null) =>
    call<unknown>("operator_run_now", { id, expectedEpoch }),
  operatorListRuns: (
    operatorId: string | null = null,
    limit = 30,
    expectedEpoch: number | null = null
  ) => call<unknown[]>("operator_list_runs", { operatorId, limit, expectedEpoch }),

  // --- Search, Graph, Tags & Properties ---
  searchNotes: (query: string) => call<NoteSearchResult[]>("search_notes", { query }),
  queryNotes: (query: Record<string, unknown>) => call<unknown[]>("query_notes", { query }),
  contentEvidence: (docIds: string[], expectedEpoch: number | null = null) =>
    call<unknown>("content_evidence", { docIds, expectedEpoch }),
  graphEdges: () => call<unknown[]>("graph_edges"),
  graphEdgesFor: (noteIds: string[]) => call<unknown[]>("graph_edges_for", { noteIds }),
  getBacklinks: (noteId: string) => call<unknown[]>("get_backlinks", { noteId }),
  resolveWikilink: (name: string) => call<string | null>("resolve_wikilink", { name }),
  flushDeferredLinks: (expectedEpoch: number | null = null) =>
    call<void>("flush_deferred_links", { expectedEpoch }),
  listTags: (expectedEpoch: number | null = null) => call<string[]>("list_tags", { expectedEpoch }),
  listPropertyKeys: (expectedEpoch: number | null = null) =>
    call<string[]>("list_property_keys", { expectedEpoch }),
  listPropertyValues: (key: string, expectedEpoch: number | null = null) =>
    call<string[]>("list_property_values", { key, expectedEpoch }),

  // --- Yjs Persistence & Sync (Binary G1/Gpe/Kpe/Tme Wire Format) ---
  loadYjsState: (docId: string, expectedEpoch: number | null = null): Promise<DecodedYjsState> =>
    invoke<ArrayBuffer>("load_yjs_state", { docId, expectedEpoch }).then(decodeLoadYjsState),
  appendYjsUpdate: (
    docId: string,
    update: Uint8Array,
    expectedEpoch: number | null = null
  ): Promise<void> =>
    invoke<void>("append_yjs_update", encodeG1Frame({ docId, expectedEpoch }, update)),
  saveYjsSnapshot: (
    docId: string,
    snapshot: Uint8Array,
    stateVector: Uint8Array,
    expectedEpoch: number | null = null,
    upTo: number | null = null
  ): Promise<void> =>
    invoke<void>(
      "save_yjs_snapshot",
      encodeG1Frame(
        { docId, expectedEpoch, snapshotLen: snapshot.byteLength, upTo },
        snapshot,
        stateVector
      )
    ),
  saveYjsStateVectors: (
    entries: Array<[string, Uint8Array]>,
    expectedEpoch: number | null = null
  ): Promise<void> =>
    invoke<void>(
      "save_yjs_state_vectors",
      encodeG1Frame(
        {
          expectedEpoch,
          entries: entries.map(([docId, sv]) => [docId, sv.byteLength]),
        },
        ...entries.map(([, sv]) => sv)
      )
    ),
  listYjsStateVectors: (expectedEpoch: number | null = null): Promise<StateVectorEntry[]> =>
    invoke<ArrayBuffer>("list_yjs_state_vectors", { expectedEpoch }).then(decodeStateVectorsFrame),
  clearYjsDoc: (docId: string, expectedEpoch: number | null = null) =>
    call<void>("clear_yjs_doc", { docId, expectedEpoch }),
  pruneYjsDocs: (live: string[], expectedEpoch: number | null = null) =>
    call<unknown>("prune_yjs_docs", { live, expectedEpoch }),
  getDiskBase: (docId: string, expectedEpoch: number | null = null) =>
    call<string | null>("get_disk_base", { docId, expectedEpoch }),
  setDiskBase: (docId: string, sha256: string, expectedEpoch: number | null = null) =>
    call<void>("set_disk_base", { docId, sha256, expectedEpoch }),
  listDiskDrift: (entries: unknown[], expectedEpoch: number | null = null) =>
    call<unknown[]>("list_disk_drift", { entries, expectedEpoch }),
  getNoteUiState: (docId: string, expectedEpoch: number | null = null) =>
    call<unknown>("get_note_ui_state", { docId, expectedEpoch }),
  setNoteUiState: (docId: string, uiState: unknown, expectedEpoch: number | null = null) =>
    call<void>("set_note_ui_state", { docId, uiState, expectedEpoch }),
  applyBootstrapBatch: (
    entries: Array<{
      docId: string;
      relPath: string;
      content: string;
      snapshot: Uint8Array;
      stateVector: Uint8Array;
    }>,
    expectedEpoch: number | null = null,
  ) => {
    const enc = new TextEncoder();
    const contentBytes = entries.map((e) => enc.encode(e.content));
    const header = {
      expectedEpoch,
      entries: entries.map((e, i) => ({
        docId: e.docId,
        relPath: e.relPath,
        contentLen: contentBytes[i].byteLength,
        snapshotLen: e.snapshot.byteLength,
        stateVectorLen: e.stateVector.byteLength,
      })),
    };
    const chunks = entries.flatMap((e, i) => [contentBytes[i], e.snapshot, e.stateVector]);
    const totalLen = chunks.reduce((acc, c) => acc + c.byteLength, 0);
    const merged = new Uint8Array(totalLen);
    let off = 0;
    for (const c of chunks) {
      merged.set(c, off);
      off += c.byteLength;
    }
    return invoke<unknown>("apply_bootstrap_batch", encodeG1Frame(header, merged));
  },
  materializeNotesBatch: (items: unknown[], expectedEpoch: number | null = null, indexOnly = false) =>
    call<unknown>("materialize_notes_batch", { items, expectedEpoch, indexOnly }),
  getSyncRules: (expectedEpoch: number | null = null) =>
    call<unknown>("get_sync_rules", { expectedEpoch }),
  setSyncRules: (doc: unknown, expectedEpoch: number | null = null) =>
    call<void>("set_sync_rules", { doc, expectedEpoch }),
  readRulesFile: (expectedEpoch: number | null = null) =>
    call<string | null>("read_rules_file", { expectedEpoch }),
  writeRulesFile: (text: string, expectedEpoch: number | null = null) =>
    call<void>("write_rules_file", { text, expectedEpoch }),
  excludedHashes: (paths: string[], expectedEpoch: number | null = null) =>
    call<unknown>("excluded_hashes", { paths, expectedEpoch }),

  // --- Skills ---
  skillsTargets: () => call<unknown[]>("skills_targets"),
  skillsScan: (target: string) => call<unknown[]>("skills_scan", { target }),
  skillsScanDevice: () => call<unknown[]>("skills_scan_device"),
  skillsReadFolder: (path: string) => call<unknown>("skills_read_folder", { path }),
  skillsReadZip: (path: string) => call<unknown>("skills_read_zip", { path }),
  skillsInstall: (args: {
    target: string;
    name: string;
    marker: unknown;
    files: unknown[];
    force?: boolean;
    replaceUnmanaged?: boolean;
  }) => call<unknown>("skills_install", args),
  skillsRemove: (args: { target: string; name: string; owner?: string; mode?: string }) =>
    call<void>("skills_remove", args),
  skillsExportZip: (dest: string, name: string, files: unknown[]) =>
    call<void>("skills_export_zip", { dest, name, files }),
  skillsListDeviceSkillFiles: (path: string) =>
    call<string[]>("skills_list_device_skill_files", { path }),
  skillsReadDeviceSkillFile: (path: string, relPath: string) =>
    call<string>("skills_read_device_skill_file", { path, relPath }),

  // --- Dashboards ---
  dashboardMountView: (path: string, epoch: number) =>
    call<unknown>("dashboard_mount_view", { path, epoch }),
  dashboardUnmountView: (lease: string, epoch: number) =>
    call<void>("dashboard_unmount_view", { lease, epoch }),
  mountDashboardLink: (url: string, bounds: DashboardBounds, onLoad: Channel<unknown>) =>
    call<unknown>("mount_dashboard_link", { url, bounds, onLoad }),
  updateDashboardLink: (label: string, bounds: DashboardBounds, visible: boolean) =>
    call<void>("update_dashboard_link", { label, bounds, visible }),
  unmountDashboardLink: (label: string) => call<void>("unmount_dashboard_link", { label }),

  // --- Window / Clipboard / App ---
  clipboardWrite: (text: string, html: string | null = null) =>
    call<void>("clipboard_write", { text, html }),
  clipboardClearIf: (expectedSha256: string) =>
    call<void>("clipboard_clear_if", { expectedSha256 }),
  launchedInBackground: () => call<boolean>("launched_in_background"),
  setBackgroundRelaunch: (background: boolean) =>
    call<void>("set_background_relaunch", { background }),

  // --- Stage 6.6 Project Intelligence ---
  projectsList: (expectedEpoch: number | null = null) =>
    call<unknown[]>("projects_list", { expectedEpoch }),
  projectsCreate: (input: unknown, expectedEpoch: number | null = null) =>
    call<unknown>("projects_create", { input, expectedEpoch }),
  projectsGet: (projectId: string, expectedEpoch: number | null = null) =>
    call<unknown>("projects_get", { projectId, expectedEpoch }),
  projectsUpdateStatus: (
    projectId: string,
    status: string,
    expectedVersion: number | null = null,
    expectedEpoch: number | null = null
  ) =>
    call<unknown>("projects_update_status", {
      projectId,
      status,
      expectedVersion,
      expectedEpoch,
    }),
  projectsWorkspaceContext: (expectedEpoch: number | null = null) =>
    call<unknown>("projects_workspace_context", { expectedEpoch }),
  projectsGetContext: (
    projectId: string,
    options: unknown = null,
    expectedEpoch: number | null = null
  ) => call<unknown>("projects_get_context", { projectId, options, expectedEpoch }),
  projectsListTasks: (projectId: string, expectedEpoch: number | null = null) =>
    call<unknown[]>("projects_list_tasks", { projectId, expectedEpoch }),
  projectsCreateTask: (
    projectId: string,
    title: string,
    description: string,
    milestoneId: string | null = null,
    priority: string | null = null,
    expectedEpoch: number | null = null
  ) =>
    call<unknown>("projects_create_task", {
      projectId,
      title,
      description,
      milestoneId,
      priority,
      expectedEpoch,
    }),
  projectsUpdateTaskStatus: (
    projectId: string,
    taskId: string,
    status: string,
    expectedVersion: number | null = null,
    expectedEpoch: number | null = null
  ) =>
    call<void>("projects_update_task_status", {
      projectId,
      taskId,
      status,
      expectedVersion,
      expectedEpoch,
    }),
  projectsListMilestones: (projectId: string, expectedEpoch: number | null = null) =>
    call<unknown[]>("projects_list_milestones", { projectId, expectedEpoch }),
  projectsCreateMilestone: (
    projectId: string,
    title: string,
    targetDate: string | null = null,
    completionCriteria: string,
    expectedEpoch: number | null = null
  ) =>
    call<unknown>("projects_create_milestone", {
      projectId,
      title,
      targetDate,
      completionCriteria,
      expectedEpoch,
    }),
  projectsListDecisions: (projectId: string, expectedEpoch: number | null = null) =>
    call<unknown[]>("projects_list_decisions", { projectId, expectedEpoch }),
  projectsRecordDecision: (
    projectId: string,
    title: string,
    decision: string,
    rationale: string,
    alternatives: string,
    consequences: string,
    expectedEpoch: number | null = null
  ) =>
    call<unknown>("projects_record_decision", {
      projectId,
      title,
      decision,
      rationale,
      alternatives,
      consequences,
      expectedEpoch,
    }),
  projectsListActivity: (
    projectId: string,
    limit: number | null = 50,
    expectedEpoch: number | null = null
  ) => call<unknown[]>("projects_list_activity", { projectId, limit, expectedEpoch }),
  projectsListAuditLog: (
    projectId: string,
    limit: number | null = 80,
    expectedEpoch: number | null = null
  ) => call<unknown[]>("projects_list_audit_log", { projectId, limit, expectedEpoch }),
  projectsRecordProgress: (
    projectId: string,
    eventType: string,
    summary: string,
    detail: string | null = null,
    expectedEpoch: number | null = null
  ) =>
    call<unknown>("projects_record_progress", {
      projectId,
      eventType,
      summary,
      detail,
      expectedEpoch,
    }),
  projectsUpdateTask: (
    taskId: string,
    input: {
      title?: string;
      description?: string;
      priority?: string;
      milestoneId?: string | null;
      expectedVersion?: number;
    },
    expectedEpoch: number | null = null
  ) => call<unknown>("projects_update_task", { taskId, input, expectedEpoch }),
  projectsDeleteTask: (
    taskId: string,
    expectedVersion: number | null,
    approved: boolean,
    expectedEpoch: number | null = null
  ) =>
    call<void>("projects_delete_task", {
      taskId,
      expectedVersion,
      approved,
      expectedEpoch,
    }),
  projectsUpdateMilestoneStatus: (
    milestoneId: string,
    status: string,
    expectedEpoch: number | null = null
  ) =>
    call<unknown>("projects_update_milestone_status", {
      milestoneId,
      status,
      expectedEpoch,
    }),
  projectsSupersedeDecision: (
    decisionId: string,
    title: string,
    decision: string,
    rationale: string,
    alternatives: string | null = null,
    consequences: string | null = null,
    expectedEpoch: number | null = null
  ) =>
    call<unknown>("projects_supersede_decision", {
      decisionId,
      title,
      decision,
      rationale,
      alternatives,
      consequences,
      expectedEpoch,
    }),
  projectsListHandoffs: (
    projectId: string,
    limit: number | null = 50,
    expectedEpoch: number | null = null
  ) => call<unknown[]>("projects_list_handoffs", { projectId, limit, expectedEpoch }),
  projectsGetLatestHandoff: (projectId: string, expectedEpoch: number | null = null) =>
    call<unknown>("projects_get_latest_handoff", { projectId, expectedEpoch }),
  projectsCreateHandoff: (
    projectId: string,
    handoff: unknown,
    expectedEpoch: number | null = null
  ) => call<unknown>("projects_create_handoff", { projectId, handoff, expectedEpoch }),

  // --- Stage 6.8: Remote Interoperability (REST/OpenAPI + MCP Streamable HTTP) ---
  remoteGetStatus: (expectedEpoch: number | null = null) =>
    call<{ config: unknown; server: unknown | null }>("remote_get_status", { expectedEpoch }),
  remoteSaveConfig: (config: unknown, expectedEpoch: number | null = null) =>
    call<unknown>("remote_save_config", { config, expectedEpoch }),
  remoteStartServer: (expectedEpoch: number | null = null) =>
    call<unknown>("remote_start_server", { expectedEpoch }),
  remoteStopServer: (expectedEpoch: number | null = null) =>
    call<void>("remote_stop_server", { expectedEpoch }),
  remoteListCredentials: (expectedEpoch: number | null = null) =>
    call<unknown[]>("remote_list_credentials", { expectedEpoch }),
  remoteCreateCredential: (input: unknown, expectedEpoch: number | null = null) =>
    call<{ metadata: unknown; secret: string }>("remote_create_credential", {
      input,
      expectedEpoch,
    }),
  remoteRevokeCredential: (credentialId: string, expectedEpoch: number | null = null) =>
    call<unknown>("remote_revoke_credential", { credentialId, expectedEpoch }),
  remoteRotateCredential: (credentialId: string, expectedEpoch: number | null = null) =>
    call<{ metadata: unknown; secret: string }>("remote_rotate_credential", {
      credentialId,
      expectedEpoch,
    }),
  remoteListSecurityEvents: (limit = 100, expectedEpoch: number | null = null) =>
    call<unknown[]>("remote_list_security_events", { limit, expectedEpoch }),

  // --- Stage 6.9: Universal Agent Context & Knowledge Synchronization ---
  syncGetStatus: (expectedEpoch: number | null = null) =>
    call<unknown>("sync_get_status", { expectedEpoch }),
  syncGetChanges: (
    cursor: string | null = null,
    options: {
      limit?: number;
      highWatermark?: number;
      projectId?: string;
      entityType?: string;
      operation?: string;
    } = {},
    expectedEpoch: number | null = null
  ) => call<unknown>("sync_get_changes", { cursor, options, expectedEpoch }),
  syncListConflicts: (
    status: string | null = null,
    limit = 50,
    expectedEpoch: number | null = null
  ) => call<unknown[]>("sync_list_conflicts", { status, limit, expectedEpoch }),
  syncGetConflict: (conflictId: string, expectedEpoch: number | null = null) =>
    call<unknown>("sync_get_conflict", { conflictId, expectedEpoch }),
  syncResolveConflict: (
    conflictId: string,
    strategy: string,
    expectedActualRev: string | null = null,
    expectedEpoch: number | null = null
  ) =>
    call<unknown>("sync_resolve_conflict", {
      conflictId,
      strategy,
      expectedActualRev,
      expectedEpoch,
    }),
  dbVerifyIntegrity: (expectedEpoch: number | null = null) =>
    call<unknown>("db_verify_integrity", { expectedEpoch }),
  backupCreate: (expectedEpoch: number | null = null) =>
    call<unknown>("backup_create", { expectedEpoch }),
  backupList: (expectedEpoch: number | null = null) =>
    call<unknown[]>("backup_list", { expectedEpoch }),
  backupVerify: (filename: string, expectedEpoch: number | null = null) =>
    call<unknown>("backup_verify", { filename, expectedEpoch }),
  backupRestore: (
    filename: string,
    targetDir: string,
    approved: boolean,
    expectedEpoch: number | null = null
  ) =>
    call<unknown>("backup_restore", {
      filename,
      targetDir,
      approved,
      expectedEpoch,
    }),
};
