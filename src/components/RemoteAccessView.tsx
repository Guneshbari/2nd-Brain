import React, { useCallback, useEffect, useMemo, useState } from "react";
import {
  Copy,
  KeyRound,
  Play,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  Square,
  Trash2,
} from "lucide-react";
import { ipc } from "../api/ipc";
import { useAppState } from "../state/appStore";

interface RemoteAccessConfig {
  enabled: boolean;
  bindAddr: string;
  port: number;
  allowNetworkExposure: boolean;
  allowedOrigins: string[];
  maxRequestsPerMin: number;
  maxBodyBytes: number;
  updatedMs: number;
}

interface RemoteServerStatus {
  running: boolean;
  bindAddr: string;
  port: number;
  endpointUrl: string;
  restBaseUrl: string;
  openapiUrl: string;
  mcpUrl: string;
  loopbackOnly: boolean;
  tlsEnabled: boolean;
  activeConnections: number;
  activeMcpSessions: number;
  lastError: string | null;
}

interface CredentialMetadata {
  id: string;
  agentId: string;
  displayName: string;
  createdMs: number;
  lastUsedMs: number | null;
  expiresMs: number | null;
  readFolders: string[];
  writeFolders: string[];
  revoked: boolean;
  revokedMs: number | null;
  status: string;
}

interface SecurityEvent {
  id: number;
  tsMs: number;
  actor: string;
  transport?: string;
  agentId?: string | null;
  module: string;
  action: string;
  targetPath: string | null;
  decision: string;
  outcome: string;
  detail: string | null;
}

const DEFAULT_CONFIG: RemoteAccessConfig = {
  enabled: false,
  bindAddr: "127.0.0.1",
  port: 47821,
  allowNetworkExposure: false,
  allowedOrigins: [],
  maxRequestsPerMin: 120,
  maxBodyBytes: 1_048_576,
  updatedMs: 0,
};

function isLoopbackAddr(addr: string): boolean {
  const t = addr.trim().toLowerCase();
  return t === "127.0.0.1" || t === "::1" || t === "localhost";
}

export const RemoteAccessView: React.FC = () => {
  const { vault } = useAppState();
  const epoch = vault?.epoch ?? null;

  const [config, setConfig] = useState<RemoteAccessConfig>(DEFAULT_CONFIG);
  const [server, setServer] = useState<RemoteServerStatus | null>(null);
  const [credentials, setCredentials] = useState<CredentialMetadata[]>([]);
  const [events, setEvents] = useState<SecurityEvent[]>([]);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const [confirmExpose, setConfirmExpose] = useState(false);
  const [originsText, setOriginsText] = useState("");
  const [issuedSecret, setIssuedSecret] = useState<{ label: string; secret: string } | null>(null);

  // Create credential form
  const [agentId, setAgentId] = useState("claude-remote");
  const [displayName, setDisplayName] = useState("Claude Remote Agent");
  const [readScopes, setReadScopes] = useState("Projects,Daily");
  const [writeScopes, setWriteScopes] = useState("Projects");
  const [expiresDays, setExpiresDays] = useState("30");

  // Integration snippets
  const [clientTab, setClientTab] = useState<"claude" | "codex" | "gemini" | "generic" | "rest">(
    "claude"
  );

  // Security event filters
  const [eventCategory, setEventCategory] = useState<
    "all" | "auth_failed" | "rate_limited" | "credential" | "mcp" | "rest" | "denied"
  >("all");
  const [agentFilter, setAgentFilter] = useState("");

  const loadAll = useCallback(async () => {
    if (!vault) return;
    setLoading(true);
    setError(null);
    try {
      const [statusRes, credsRes, evRes] = await Promise.all([
        ipc.remoteGetStatus(epoch),
        ipc.remoteListCredentials(epoch),
        ipc.remoteListSecurityEvents(100, epoch),
      ]);
      const cfg = statusRes.config as RemoteAccessConfig;
      setConfig(cfg);
      setOriginsText((cfg.allowedOrigins ?? []).join(", "));
      setServer((statusRes.server as RemoteServerStatus | null) ?? null);
      setCredentials(Array.isArray(credsRes) ? (credsRes as CredentialMetadata[]) : []);
      setEvents(Array.isArray(evRes) ? (evRes as SecurityEvent[]) : []);
    } catch (err) {
      setError(`Failed to load Remote Access state: ${String(err)}`);
    } finally {
      setLoading(false);
    }
  }, [vault, epoch]);

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  const parseOrigins = () =>
    originsText
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);

  const handleSaveConfig = async (allowExposeOverride?: boolean) => {
    if (busy) return;
    const isNonLoopback = !isLoopbackAddr(config.bindAddr);
    const allowExpose = allowExposeOverride ?? config.allowNetworkExposure;
    if (isNonLoopback && !allowExpose) {
      setConfirmExpose(true);
      return;
    }
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const next: RemoteAccessConfig = {
        ...config,
        allowNetworkExposure: isNonLoopback ? allowExpose : false,
        allowedOrigins: parseOrigins(),
      };
      const saved = (await ipc.remoteSaveConfig(next, epoch)) as RemoteAccessConfig;
      setConfig(saved);
      setConfirmExpose(false);
      setNotice("Remote access configuration saved.");
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleStart = async () => {
    if (busy) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await ipc.remoteSaveConfig(
        { ...config, allowedOrigins: parseOrigins() },
        epoch
      );
      const st = (await ipc.remoteStartServer(epoch)) as RemoteServerStatus;
      setServer(st);
      setNotice(`Remote server listening on ${st.endpointUrl} (plain HTTP).`);
      await loadAll();
    } catch (err) {
      setError(`Server failed to start: ${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleStop = async () => {
    if (busy) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await ipc.remoteStopServer(epoch);
      setServer(null);
      setNotice("Remote server stopped.");
      await loadAll();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleCreateCredential = async (e: React.FormEvent) => {
    e.preventDefault();
    if (busy) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const reads = readScopes
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean);
      const writes = writeScopes
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean);
      const expDays = expiresDays.trim() ? Number.parseInt(expiresDays.trim(), 10) : null;
      const issued = await ipc.remoteCreateCredential(
        {
          agentId: agentId.trim(),
          displayName: displayName.trim(),
          readFolders: reads,
          writeFolders: writes,
          expiresInDays: expDays && expDays > 0 ? expDays : null,
        },
        epoch
      );
      const meta = issued.metadata as CredentialMetadata;
      setIssuedSecret({ label: `${meta.displayName} (${meta.id})`, secret: issued.secret });
      await loadAll();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleRevoke = async (cred: CredentialMetadata) => {
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      await ipc.remoteRevokeCredential(cred.id, epoch);
      setNotice(`Revoked credential "${cred.displayName}".`);
      await loadAll();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleRotate = async (cred: CredentialMetadata) => {
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      const rotated = await ipc.remoteRotateCredential(cred.id, epoch);
      setIssuedSecret({ label: `Rotated: ${cred.displayName} (${cred.id})`, secret: rotated.secret });
      await loadAll();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const endpointBase = server?.endpointUrl || `http://${config.bindAddr}:${config.port}`;
  const snippet = useMemo(() => {
    const tokenPlaceholder = "<YOUR_SB_TOKEN>";
    if (clientTab === "rest") {
      return `# Health check\ncurl ${endpointBase}/api/v1/health\n\n# OpenAPI 3.1 spec\ncurl ${endpointBase}/api/v1/openapi.json\n\n# Authenticated project context\ncurl -H "Authorization: Bearer ${tokenPlaceholder}" \\\n  ${endpointBase}/api/v1/workspace/context`;
    }
    return JSON.stringify(
      {
        mcpServers: {
          "2nd-brain": {
            url: `${endpointBase}/mcp`,
            transport: "streamable-http",
            headers: {
              Authorization: `Bearer ${tokenPlaceholder}`,
            },
          },
        },
      },
      null,
      2
    );
  }, [clientTab, endpointBase]);

  const filteredEvents = useMemo(() => {
    const aq = agentFilter.trim().toLowerCase();
    return events.filter((ev) => {
      if (aq && !ev.actor.toLowerCase().includes(aq) && !(ev.agentId ?? "").toLowerCase().includes(aq)) {
        return false;
      }
      if (eventCategory === "all") return true;
      if (eventCategory === "auth_failed") return ev.action === "auth_failed";
      if (eventCategory === "rate_limited") return ev.action === "rate_limited";
      if (eventCategory === "credential") return ev.action.startsWith("credential_");
      if (eventCategory === "mcp") return ev.transport === "mcp";
      if (eventCategory === "rest") return ev.transport === "rest";
      if (eventCategory === "denied") return ev.decision === "deny";
      return true;
    });
  }, [events, eventCategory, agentFilter]);

  return (
    <div className="sb-page" style={{ maxWidth: 1160 }}>
      <div className="sb-page-header">
        <div>
          <h2 className="sb-page-title" style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <KeyRound size={22} style={{ color: "var(--sb-accent)" }} />
            Remote Access &amp; Interoperability
          </h2>
          <p className="sb-page-subtitle">
            Disabled by default. Exposes the shared Knowledge API via versioned REST/OpenAPI and
            authenticated MCP Streamable HTTP. Zero embedded LLM execution.
          </p>
        </div>
        <button type="button" className="sb-btn" disabled={loading} onClick={() => void loadAll()}>
          <RefreshCw size={15} className={loading ? "sb-spin" : undefined} />
          Refresh
        </button>
      </div>

      {error && <div className="sb-error-banner">{error}</div>}
      {notice && <div className="sb-success-banner">{notice}</div>}

      <div className="sb-error-banner" style={{ display: "flex", gap: 8, alignItems: "center" }}>
        <ShieldAlert size={16} style={{ flexShrink: 0 }} />
        <span>
          <strong>Plain HTTP only:</strong> 2nd Brain does not terminate TLS directly. For any
          remote/LAN deployment, place this server behind a TLS-terminating reverse proxy (e.g.,
          Caddy, nginx, or Tailscale) and keep it bound to <code>127.0.0.1</code>.
        </span>
      </div>

      {issuedSecret && (
        <section className="sb-dash-section" aria-label="One-time secret display">
          <div className="sb-dash-section-head">
            <strong>Copy your secret now — shown only once</strong>
            <button type="button" className="sb-btn" onClick={() => setIssuedSecret(null)}>
              Dismiss
            </button>
          </div>
          <p className="sb-settings-help" style={{ margin: 0 }}>{issuedSecret.label}</p>
          <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
            <code className="sb-mono-box" style={{ flex: 1, margin: 0 }}>
              {issuedSecret.secret}
            </code>
            <button
              type="button"
              className="sb-btn sb-btn-primary"
              onClick={() => {
                void navigator.clipboard?.writeText(issuedSecret.secret);
                setNotice("Credential secret copied to clipboard.");
              }}
            >
              <Copy size={14} /> Copy secret
            </button>
          </div>
        </section>
      )}

      {confirmExpose && (
        <section className="sb-dash-section" aria-label="Network exposure confirmation">
          <h3 style={{ margin: 0, color: "var(--sb-danger)" }}>Confirm non-loopback exposure</h3>
          <p className="sb-settings-help">
            Binding to <strong>{config.bindAddr}</strong> exposes plain HTTP beyond this machine.
            Ensure a TLS reverse proxy and firewall rules are in place first.
          </p>
          <div style={{ display: "flex", gap: 8 }}>
            <button
              type="button"
              className="sb-btn sb-btn-danger"
              onClick={() => void handleSaveConfig(true)}
            >
              Confirm network exposure
            </button>
            <button type="button" className="sb-btn" onClick={() => setConfirmExpose(false)}>
              Cancel
            </button>
          </div>
        </section>
      )}

      <section className="sb-dash-section">
        <div className="sb-dash-section-head">
          <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
            <ShieldCheck size={16} />
            <strong>Server Configuration</strong>
            <span className="sb-dash-usecase-pill">{server?.running ? "Running" : "Stopped"}</span>
            <span className="sb-dash-usecase-pill">
              {isLoopbackAddr(config.bindAddr) ? "Localhost only" : "Network-exposed"}
            </span>
            <span className="sb-dash-usecase-pill">No native TLS</span>
          </div>
          <div style={{ display: "flex", gap: 8 }}>
            {server?.running ? (
              <button
                type="button"
                className="sb-btn sb-btn-danger"
                disabled={busy}
                onClick={() => void handleStop()}
              >
                <Square size={14} /> Stop server
              </button>
            ) : (
              <button
                type="button"
                className="sb-btn sb-btn-primary"
                disabled={busy}
                onClick={() => void handleStart()}
              >
                <Play size={14} /> Start server
              </button>
            )}
          </div>
        </div>

        <div className="sb-dash-layout">
          <div>
            <label className="sb-field-label" htmlFor="ra-bind">Bind address</label>
            <input
              id="ra-bind"
              className="sb-input"
              value={config.bindAddr}
              onChange={(e) => setConfig((c) => ({ ...c, bindAddr: e.target.value }))}
            />
          </div>
          <div>
            <label className="sb-field-label" htmlFor="ra-port">Port</label>
            <input
              id="ra-port"
              className="sb-input"
              type="number"
              min={1}
              max={65535}
              value={config.port}
              onChange={(e) =>
                setConfig((c) => ({ ...c, port: Number.parseInt(e.target.value, 10) || 47821 }))
              }
            />
          </div>
          <div>
            <label className="sb-field-label" htmlFor="ra-rpm">Rate limit (req/min)</label>
            <input
              id="ra-rpm"
              className="sb-input"
              type="number"
              value={config.maxRequestsPerMin}
              onChange={(e) =>
                setConfig((c) => ({
                  ...c,
                  maxRequestsPerMin: Number.parseInt(e.target.value, 10) || 120,
                }))
              }
            />
          </div>
          <div>
            <label className="sb-field-label" htmlFor="ra-origins">Allowed origins (comma-separated)</label>
            <input
              id="ra-origins"
              className="sb-input"
              placeholder="http://localhost:5173"
              value={originsText}
              onChange={(e) => setOriginsText(e.target.value)}
            />
          </div>
        </div>

        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
          <div className="sb-mono-path">
            REST: {endpointBase}/api/v1 · OpenAPI: {endpointBase}/api/v1/openapi.json · MCP:{" "}
            {endpointBase}/mcp
            {server?.running
              ? ` · connections: ${server.activeConnections} · MCP sessions: ${server.activeMcpSessions}`
              : ""}
          </div>
          <button type="button" className="sb-btn" disabled={busy} onClick={() => void handleSaveConfig()}>
            Save configuration
          </button>
        </div>
      </section>

      <section className="sb-dash-section">
        <div className="sb-dash-section-head">
          <strong>Agent Credentials</strong>
          <span className="sb-dash-usecase-pill">{credentials.length} total</span>
        </div>

        <form onSubmit={(e) => void handleCreateCredential(e)} className="sb-settings-stack">
          <div className="sb-dash-layout">
            <div>
              <label className="sb-field-label" htmlFor="cred-agent">Agent ID</label>
              <input id="cred-agent" className="sb-input" value={agentId} onChange={(e) => setAgentId(e.target.value)} required />
            </div>
            <div>
              <label className="sb-field-label" htmlFor="cred-name">Display name</label>
              <input id="cred-name" className="sb-input" value={displayName} onChange={(e) => setDisplayName(e.target.value)} required />
            </div>
            <div>
              <label className="sb-field-label" htmlFor="cred-reads">Read folders</label>
              <input id="cred-reads" className="sb-input" value={readScopes} onChange={(e) => setReadScopes(e.target.value)} required />
            </div>
            <div>
              <label className="sb-field-label" htmlFor="cred-writes">Write folders (subset of read)</label>
              <input id="cred-writes" className="sb-input" placeholder="Leave blank for read-only" value={writeScopes} onChange={(e) => setWriteScopes(e.target.value)} />
            </div>
            <div>
              <label className="sb-field-label" htmlFor="cred-exp">Expires in days (blank = never)</label>
              <input id="cred-exp" className="sb-input" type="number" min={1} value={expiresDays} onChange={(e) => setExpiresDays(e.target.value)} />
            </div>
          </div>
          <div>
            <button type="submit" className="sb-btn sb-btn-primary" disabled={busy}>
              <KeyRound size={14} /> Create credential
            </button>
          </div>
        </form>

        {credentials.length === 0 ? (
          <p className="sb-settings-help" style={{ margin: 0 }}>
            No agent credentials issued yet.
          </p>
        ) : (
          <div className="sb-settings-list">
            {credentials.map((c) => (
              <div key={c.id} className="sb-settings-row">
                <div style={{ minWidth: 0 }}>
                  <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
                    <strong>{c.displayName}</strong>
                    <span className="sb-dash-usecase-pill">{c.status}</span>
                    <span className="sb-mono-path">{c.agentId}</span>
                  </div>
                  <div className="sb-mono-path">
                    read: [{c.readFolders.join(", ")}] · write: [{c.writeFolders.join(", ") || "read-only"}]
                    {c.lastUsedMs ? ` · last used ${new Date(c.lastUsedMs).toLocaleString()}` : " · never used"}
                  </div>
                </div>
                {!c.revoked && (
                  <div style={{ display: "flex", gap: 6 }}>
                    <button type="button" className="sb-btn" disabled={busy} onClick={() => void handleRotate(c)}>
                      Rotate
                    </button>
                    <button type="button" className="sb-btn sb-btn-danger" disabled={busy} onClick={() => void handleRevoke(c)}>
                      <Trash2 size={14} /> Revoke
                    </button>
                  </div>
                )}
              </div>
            ))}
          </div>
        )}
      </section>

      <section className="sb-dash-section">
        <div className="sb-dash-section-head">
          <strong>Agent Integration Instructions</strong>
          <button
            type="button"
            className="sb-btn"
            onClick={() => {
              void navigator.clipboard?.writeText(snippet);
              setNotice("Connection snippet copied to clipboard.");
            }}
          >
            <Copy size={14} /> Copy snippet
          </button>
        </div>
        <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
          {(["claude", "codex", "gemini", "generic", "rest"] as const).map((tab) => (
            <button
              key={tab}
              type="button"
              className={`sb-btn${clientTab === tab ? " sb-btn-primary" : ""}`}
              style={{ height: 28, padding: "0 10px", fontSize: 12, borderRadius: 999 }}
              onClick={() => setClientTab(tab)}
            >
              {tab}
            </button>
          ))}
        </div>
        <pre className="sb-mono-box" style={{ margin: 0, overflow: "auto" }}>
          {snippet}
        </pre>
      </section>

      <section className="sb-dash-section" aria-label="Security monitoring">
        <div className="sb-dash-section-head">
          <strong>Security Events</strong>
          <input
            className="sb-input"
            style={{ width: 200 }}
            placeholder="Filter by agent..."
            value={agentFilter}
            onChange={(e) => setAgentFilter(e.target.value)}
          />
        </div>
        <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
          {(
            ["all", "auth_failed", "rate_limited", "credential", "mcp", "rest", "denied"] as const
          ).map((cat) => (
            <button
              key={cat}
              type="button"
              className={`sb-btn${eventCategory === cat ? " sb-btn-primary" : ""}`}
              style={{ height: 28, padding: "0 10px", fontSize: 12, borderRadius: 999 }}
              onClick={() => setEventCategory(cat)}
            >
              {cat}
            </button>
          ))}
        </div>
        {filteredEvents.length === 0 ? (
          <p className="sb-settings-help" style={{ margin: 0 }}>
            No matching security events.
          </p>
        ) : (
          <div className="sb-settings-list">
            {filteredEvents.slice(0, 30).map((ev) => (
              <div key={ev.id} className="sb-update-card">
                <div className="sb-update-card-head">
                  <span className="sb-dash-usecase-pill">{ev.transport || "unknown"}</span>
                  <span className="sb-dash-usecase-pill">{ev.actor}</span>
                  <span className="sb-dash-usecase-pill">{ev.decision}</span>
                  <span className="sb-mono-path">{new Date(ev.tsMs).toLocaleString()}</span>
                </div>
                <p style={{ margin: 0 }}>
                  <strong>
                    {ev.module}:{ev.action}
                  </strong>
                  {ev.targetPath ? ` → ${ev.targetPath}` : ""} ({ev.outcome})
                </p>
              </div>
            ))}
          </div>
        )}
      </section>
    </div>
  );
};
