import React, { useEffect, useState } from "react";
import { Channel } from "@tauri-apps/api/core";
import { Play, Square, RefreshCw } from "lucide-react";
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
    <div className="dashboard-agent-dialog" style={{ padding: 20 }}>
      <div className="dashboard-agent-heading" style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 12 }}>
        <h2 style={{ margin: 0 }}>Agent Runner</h2>
        <button type="button" onClick={refreshAgents} style={{ display: "flex", alignItems: "center", gap: 4 }}>
          <RefreshCw size={14} /> Detect CLIs
        </button>
      </div>

      <div style={{ display: "flex", gap: 8, marginBottom: 12 }}>
        {agents.length === 0 ? (
          <span style={{ opacity: 0.7, fontSize: 13 }}>No agent CLIs detected (or stubbed in Phase 3B).</span>
        ) : (
          agents.map((a) => (
            <button
              key={a.id}
              type="button"
              onClick={() => setSelectedAgent(a.id)}
              className="dashboard-agent-status-pill"
              style={{ fontWeight: selectedAgent === a.id ? 700 : 400 }}
            >
              {a.name} ({a.available ? "ready" : "missing"})
            </button>
          ))
        )}
      </div>

      <form onSubmit={handleRun} className="dashboard-agent-composer" style={{ display: "flex", gap: 8, marginBottom: 12 }}>
        <input
          type="text"
          value={prompt}
          onChange={(e) => setPrompt(e.target.value)}
          placeholder="Ask Claude Code or Codex to work in this vault..."
          style={{ flex: 1, padding: "8px 10px" }}
        />
        {runningId ? (
          <button type="button" onClick={() => ipc.cancelAgent(runningId)} className="dashboard-agent-stop">
            <Square size={14} /> Stop
          </button>
        ) : (
          <button type="submit" className="btn-primary" style={{ display: "flex", alignItems: "center", gap: 4 }}>
            <Play size={14} /> Run
          </button>
        )}
      </form>

      <div className="dashboard-agent-output" style={{ maxHeight: 320, overflow: "auto", fontFamily: "monospace", fontSize: 12 }}>
        {events.map((ev, i) => (
          <div key={i}>{ev}</div>
        ))}
      </div>
    </div>
  );
};
