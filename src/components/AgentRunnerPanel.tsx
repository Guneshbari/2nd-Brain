import React, { useEffect, useState } from "react";
import { Channel } from "@tauri-apps/api/core";
import { Play, RefreshCw, Square } from "lucide-react";
import { ipc } from "../api/ipc";
import { useAppState } from "../state/appStore";

export const AgentRunnerPanel: React.FC = () => {
  const { agents, refreshAgents, vault } = useAppState();
  const [prompt, setPrompt] = useState("");
  const [selectedAgent, setSelectedAgent] = useState("claude");
  const [events, setEvents] = useState<string[]>([]);
  const [runningId, setRunningId] = useState<string | null>(null);

  useEffect(() => {
    refreshAgents();
  }, []);

  const handleRun = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!prompt.trim() || !vault) return;
    const runId = `run_${Date.now()}`;
    setRunningId(runId);
    setEvents([]);
    const channel = new Channel<unknown>();
    channel.onmessage = (msg) => {
      setEvents((prev) => [...prev, JSON.stringify(msg)]);
    };
    try {
      await ipc.runAgent(
        { runId, agent: selectedAgent, prompt, vaultEpoch: vault.epoch ?? 0 },
        channel
      );
    } catch (err) {
      setEvents((prev) => [...prev, `Error: ${String(err)}`]);
    } finally {
      setRunningId(null);
    }
  };

  return (
    <div className="sb-page">
      <div className="sb-page-header">
        <div>
          <h2 className="sb-page-title">Agents</h2>
          <p className="sb-page-subtitle">
            Run local CLI agents scoped to the active vault directory.
          </p>
        </div>
        <button type="button" className="sb-btn" onClick={refreshAgents}>
          <RefreshCw size={13} /> Detect CLIs
        </button>
      </div>

      <div className="sb-pill-row">
        {agents.length === 0 ? (
          <span style={{ color: "var(--sb-muted)", fontSize: 13 }}>
            No agent CLIs detected on this machine.
          </span>
        ) : (
          agents.map((a) => (
            <button
              key={a.id}
              type="button"
              onClick={() => setSelectedAgent(a.id)}
              className={`sb-agent-pill${selectedAgent === a.id ? " active" : ""}`}
            >
              <span className={`sb-dot${a.available ? " ready" : ""}`} />
              <span>{a.name}</span>
              <span style={{ fontSize: 11, color: "var(--sb-muted)" }}>
                {a.available ? "ready" : "missing"}
              </span>
            </button>
          ))
        )}
      </div>

      <form onSubmit={(e) => void handleRun(e)} style={{ display: "flex", gap: 8 }}>
        <input
          type="text"
          className="sb-input"
          value={prompt}
          onChange={(e) => setPrompt(e.target.value)}
          placeholder="Ask Claude Code or Codex to work in this vault..."
          style={{ height: 38 }}
        />
        {runningId ? (
          <button
            type="button"
            className="sb-btn sb-btn-danger"
            onClick={() => void ipc.cancelAgent(runningId)}
            style={{ height: 38, padding: "0 16px" }}
          >
            <Square size={13} /> Stop
          </button>
        ) : (
          <button
            type="submit"
            className="sb-btn sb-btn-primary"
            disabled={!prompt.trim() || !vault}
            style={{ height: 38, padding: "0 18px" }}
          >
            <Play size={13} /> Run
          </button>
        )}
      </form>

      <div className="sb-terminal">
        {events.length === 0 ? (
          <span style={{ color: "var(--sb-muted)" }}>
            Execution output will stream here when an agent run starts.
          </span>
        ) : (
          events.map((ev, i) => <div key={i}>{ev}</div>)
        )}
      </div>
    </div>
  );
};
