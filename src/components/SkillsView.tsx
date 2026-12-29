import React, { useCallback, useEffect, useState } from "react";
import { FolderOpen, RefreshCw, Trash2 } from "lucide-react";
import { ipc } from "../api/ipc";

interface SkillTarget {
  target: string;
  path: string;
  exists: boolean;
  verified?: boolean;
}

interface ScannedSkill {
  target?: string;
  name?: string;
  slug?: string;
  description?: string;
  path?: string;
}

export const SkillsView: React.FC = () => {
  const [targets, setTargets] = useState<SkillTarget[]>([]);
  const [skills, setSkills] = useState<ScannedSkill[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const loadSkills = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [t, s] = await Promise.all([
        ipc.skillsTargets().catch(() => []),
        ipc.skillsScanDevice().catch(() => []),
      ]);
      setTargets(Array.isArray(t) ? (t as SkillTarget[]) : []);
      setSkills(Array.isArray(s) ? (s as ScannedSkill[]) : []);
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadSkills();
  }, [loadSkills]);

  const handleRemove = async (target: string, name: string) => {
    try {
      setError(null);
      await ipc.skillsRemove({ target, name });
      await loadSkills();
    } catch (err) {
      setError(String(err));
    }
  };

  return (
    <div className="sb-page">
      <div className="sb-page-header">
        <div>
          <h2 className="sb-page-title">Skills</h2>
          <p className="sb-page-subtitle">
            {targets.filter((t) => t.exists).length} active skill target
            {targets.filter((t) => t.exists).length === 1 ? "" : "s"} · {skills.length} discovered
            skill{skills.length === 1 ? "" : "s"}
          </p>
        </div>
        <button
          type="button"
          className="sb-btn"
          onClick={() => void loadSkills()}
          disabled={loading}
        >
          <RefreshCw size={14} /> {loading ? "Scanning..." : "Rescan"}
        </button>
      </div>

      {error && <div className="sb-error-banner" style={{ marginBottom: 16 }}>{error}</div>}

      <div className="sb-section-label" style={{ marginBottom: 8 }}>
        Target Directories
      </div>
      <div className="sb-settings-list" style={{ marginBottom: 24 }}>
        {targets.map((t) => (
          <div key={t.target} className="sb-settings-row">
            <div style={{ display: "flex", alignItems: "center", gap: 10, minWidth: 0 }}>
              <FolderOpen size={15} style={{ flexShrink: 0, opacity: 0.7 }} />
              <div style={{ minWidth: 0 }}>
                <div style={{ fontSize: 14, fontWeight: 600 }}>{t.target}</div>
                <div className="sb-mono-path">{t.path}</div>
              </div>
            </div>
            <span className={`sb-dot${t.exists ? " ready" : ""}`} title={t.exists ? "Found" : "Missing"} />
          </div>
        ))}
      </div>

      <div className="sb-section-label" style={{ marginBottom: 8 }}>
        Installed Skills
      </div>
      {skills.length === 0 ? (
        <div className="sb-list-tile" style={{ color: "var(--sb-muted)" }}>
          No local skills discovered yet.
        </div>
      ) : (
        <div className="sb-list-grid">
          {skills.map((s, idx) => {
            const name = s.name || s.slug || "Unnamed skill";
            const canRemove = Boolean(s.target && s.slug && (s.target === "claude" || s.target === "agents"));
            return (
              <div key={`${s.target ?? "dev"}-${name}-${idx}`} className="sb-skill-card">
                <div style={{ minWidth: 0 }}>
                  <strong style={{ fontSize: 14 }}>{name}</strong>
                  {s.target && (
                    <div style={{ fontSize: 12, color: "var(--sb-muted)" }}>{s.target}</div>
                  )}
                  {s.description && (
                    <p style={{ margin: "6px 0 0", fontSize: 13, color: "var(--sb-text-dim)" }}>
                      {s.description}
                    </p>
                  )}
                </div>
                {canRemove && s.target && s.slug && (
                  <button
                    type="button"
                    className="sb-icon-btn sb-dialog-close"
                    title={`Remove ${name}`}
                    aria-label={`Remove ${name}`}
                    onClick={() => void handleRemove(s.target!, s.slug!)}
                  >
                    <Trash2 size={14} />
                  </button>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
};
