import React, { useEffect, useMemo, useState } from "react";
import { ArrowLeft, Check, Folder, Search, X } from "lucide-react";
import { ipc } from "../api/ipc";
import {
  DASHBOARD_TEMPLATE_CATEGORIES,
  DASHBOARD_TEMPLATES,
  sanitizeDashboardFileName,
  setHomeDashboardPath,
  templateUrl,
  type DashboardTemplateCategory,
  type DashboardTemplateDef,
} from "../lib/dashboardTemplates";
import { recordWorkspaceUpdate } from "../lib/workspaceUpdates";
import { useAppState } from "../state/appStore";

interface HtmlDashboardGalleryModalProps {
  open: boolean;
  onClose: () => void;
  onCreated?: (relPath: string, folder: string) => void | Promise<void>;
}

const TemplateMiniPreview: React.FC<{ template: DashboardTemplateDef }> = ({ template }) => {
  const cardBg = template.isDark ? "rgba(255,255,255,0.06)" : "rgba(15,23,42,0.05)";
  const lineBg = template.isDark ? "rgba(255,255,255,0.16)" : "rgba(15,23,42,0.14)";
  return (
    <div className="sb-dash-thumb" style={{ background: template.surface }}>
      <div className="sb-dash-thumb-row">
        {[template.accent, template.secondary, template.accent, template.secondary].map((c, i) => (
          <div key={i} className="sb-dash-thumb-kpi" style={{ background: cardBg }}>
            <span className="sb-dash-thumb-dot" style={{ background: c }} />
            <span className="sb-dash-thumb-line" style={{ background: lineBg }} />
          </div>
        ))}
      </div>
      <div className="sb-dash-thumb-main" style={{ background: cardBg }}>
        <svg viewBox="0 0 120 48" style={{ flex: 1, height: "100%" }} aria-hidden="true">
          <path
            d="M4 38 L22 28 L42 32 L62 18 L82 22 L102 10 L116 14 L116 44 L4 44 Z"
            fill={template.accent}
            fillOpacity="0.22"
          />
          <polyline
            points="4,38 22,28 42,32 62,18 82,22 102,10 116,14"
            fill="none"
            stroke={template.accent}
            strokeWidth="2.5"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
          <polyline
            points="4,41 22,35 42,30 62,27 82,29 102,18 116,21"
            fill="none"
            stroke={template.secondary}
            strokeWidth="1.8"
            strokeLinecap="round"
            strokeLinejoin="round"
            opacity="0.85"
          />
        </svg>
        <svg viewBox="0 0 44 44" style={{ width: 40, height: 40, flexShrink: 0 }} aria-hidden="true">
          <circle cx="22" cy="22" r="14" fill="none" stroke={lineBg} strokeWidth="6" />
          <circle
            cx="22"
            cy="22"
            r="14"
            fill="none"
            stroke={template.accent}
            strokeWidth="6"
            strokeDasharray="48 88"
            transform="rotate(-90 22 22)"
          />
          <circle
            cx="22"
            cy="22"
            r="14"
            fill="none"
            stroke={template.secondary}
            strokeWidth="6"
            strokeDasharray="24 88"
            strokeDashoffset="-48"
            transform="rotate(-90 22 22)"
          />
        </svg>
      </div>
    </div>
  );
};

export const HtmlDashboardGalleryModal: React.FC<HtmlDashboardGalleryModalProps> = ({
  open,
  onClose,
  onCreated,
}) => {
  const { vault, tree, refreshTree, selectFile } = useAppState();
  const [category, setCategory] = useState<DashboardTemplateCategory>("All styles");
  const [query, setQuery] = useState("");
  const [previewTemplate, setPreviewTemplate] = useState<DashboardTemplateDef | null>(null);
  const [setupTemplate, setSetupTemplate] = useState<DashboardTemplateDef | null>(null);
  const [fileName, setFileName] = useState("");
  const [folder, setFolder] = useState("Dashboards");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setPreviewTemplate(null);
    setSetupTemplate(null);
    setError(null);
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (setupTemplate) setSetupTemplate(null);
        else if (previewTemplate) setPreviewTemplate(null);
        else onClose();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, setupTemplate, previewTemplate, onClose]);

  const folderOptions = useMemo(() => {
    const topDirs = Array.from(
      new Set(
        tree
          .filter((e) => e.isDir && !e.path.includes("/") && !e.path.startsWith("."))
          .map((e) => e.path)
      )
    ).sort((a, b) => a.localeCompare(b));
    if (!topDirs.includes("Dashboards")) {
      topDirs.push("Dashboards");
    }
    return topDirs;
  }, [tree]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return DASHBOARD_TEMPLATES.filter((t) => {
      const catOk = category === "All styles" || t.category === category;
      const qOk =
        !q ||
        t.name.toLowerCase().includes(q) ||
        t.category.toLowerCase().includes(q) ||
        t.vendor.toLowerCase().includes(q);
      return catOk && qOk;
    });
  }, [category, query]);

  if (!open) return null;

  const openSetup = (t: DashboardTemplateDef) => {
    setSetupTemplate(t);
    setFileName(t.name);
    setFolder("Dashboards");
    setError(null);
  };

  const handleSetAsHome = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!vault || !setupTemplate || saving) return;
    setSaving(true);
    setError(null);
    try {
      const res = await fetch(templateUrl(setupTemplate));
      if (!res.ok) {
        throw new Error(`Could not load template "${setupTemplate.name}" (${res.status})`);
      }
      const html = await res.text();
      const safeName = sanitizeDashboardFileName(fileName);
      const targetFolder = folder.trim();
      const relPath = targetFolder ? `${targetFolder}/${safeName}.html` : `${safeName}.html`;
      const epoch = vault.epoch ?? null;

      if (targetFolder) {
        await ipc.ensureFolder(targetFolder, epoch);
      }
      await ipc.writeNote(relPath, html, epoch);
      await refreshTree();
      setHomeDashboardPath(vault.path, relPath);
      recordWorkspaceUpdate(
        {
          kind: "success",
          title: "Dashboard created",
          detail: `Saved "${relPath}" and set it as vault Home.`,
        },
        vault.path
      );
      await onCreated?.(relPath, targetFolder);
      await selectFile({
        path: relPath,
        name: `${safeName}.html`,
        isDir: false,
        ext: "html",
      });
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  };

  // Step 3: Set up <Template Name>
  if (setupTemplate) {
    return (
      <div
        className="sb-backdrop"
        onMouseDown={(e) => {
          if (e.target === e.currentTarget) setSetupTemplate(null);
        }}
      >
        <div
          className="sb-dialog"
          style={{ maxWidth: 480 }}
          role="dialog"
          aria-modal="true"
          aria-label={`Set up ${setupTemplate.name}`}
        >
          <div className="sb-dialog-header">
            <h3 className="sb-dialog-title">Set up {setupTemplate.name}</h3>
            <button
              type="button"
              className="sb-icon-btn sb-dialog-close"
              aria-label="Close"
              title="Close"
              onClick={() => setSetupTemplate(null)}
            >
              <X size={19} />
            </button>
          </div>
          <form onSubmit={(e) => void handleSetAsHome(e)} className="sb-dialog-body" style={{ gap: 16 }}>
            <p className="sb-settings-help" style={{ margin: 0 }}>
              Give your dashboard a name and choose where to save it. Missing folders are created automatically.
            </p>

            <div>
              <label className="sb-field-label" htmlFor="sb-dash-filename">
                File name
              </label>
              <div className="sb-dash-filename-wrap">
                <input
                  id="sb-dash-filename"
                  className="sb-input"
                  value={fileName}
                  onChange={(e) => setFileName(e.target.value)}
                  placeholder="Material Dashboard"
                  autoFocus
                />
                <span className="sb-dash-ext-badge">.html</span>
              </div>
            </div>

            <div>
              <label className="sb-field-label" htmlFor="sb-dash-folder">
                Folder
              </label>
              <div className="sb-dash-folder-select-wrap">
                <Folder size={15} className="sb-search-input-icon" />
                <select
                  id="sb-dash-folder"
                  className="sb-input"
                  style={{ paddingLeft: 36 }}
                  value={folder}
                  onChange={(e) => setFolder(e.target.value)}
                >
                  <option value="">Vault root</option>
                  {folderOptions.map((f) => (
                    <option key={f} value={f}>
                      {f}
                    </option>
                  ))}
                </select>
              </div>
            </div>

            {error && <div className="sb-error-banner">{error}</div>}

            <div style={{ display: "flex", justifyContent: "flex-end", gap: 8, marginTop: 4 }}>
              <button
                type="button"
                className="sb-btn"
                onClick={() => setSetupTemplate(null)}
                disabled={saving}
              >
                Cancel
              </button>
              <button type="submit" className="sb-btn sb-btn-primary" disabled={saving}>
                <Check size={15} /> {saving ? "Creating..." : "Set as Home"}
              </button>
            </div>
          </form>
        </div>
      </div>
    );
  }

  // Step 1 & Step 2: Gallery or Live Preview
  return (
    <div
      className="sb-backdrop"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        className="sb-dialog sb-dialog-wide"
        role="dialog"
        aria-modal="true"
        aria-label="New dashboard"
      >
        <div className="sb-dialog-header">
          <div>
            <h3 className="sb-dialog-title">New dashboard</h3>
            <p className="sb-settings-help" style={{ margin: "2px 0 0" }}>
              Choose a standalone HTML dashboard design. Preview it live, then save it into your vault.
            </p>
          </div>
          <button
            type="button"
            className="sb-icon-btn sb-dialog-close"
            aria-label="Close"
            title="Close"
            onClick={onClose}
          >
            <X size={19} />
          </button>
        </div>

        {previewTemplate ? (
          <div className="sb-dash-preview-shell">
            <div className="sb-dash-preview-bar">
              <button
                type="button"
                className="sb-btn"
                onClick={() => setPreviewTemplate(null)}
              >
                <ArrowLeft size={15} /> All templates
              </button>
              <span className="sb-dash-preview-title">
                <strong>{previewTemplate.name}</strong>
                <span> · {previewTemplate.vendor}</span>
              </span>
              <button
                type="button"
                className="sb-btn sb-btn-primary"
                onClick={() => openSetup(previewTemplate)}
              >
                Use this template
              </button>
            </div>
            <iframe
              title={`${previewTemplate.name} preview`}
              src={templateUrl(previewTemplate)}
              className="sb-dash-preview-iframe"
              sandbox="allow-scripts allow-same-origin"
            />
          </div>
        ) : (
          <>
            <div className="sb-dash-gallery-toolbar">
              <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
                {DASHBOARD_TEMPLATE_CATEGORIES.map((cat) => (
                  <button
                    key={cat}
                    type="button"
                    className={`sb-btn${category === cat ? " sb-btn-primary" : ""}`}
                    style={{ height: 34, padding: "0 14px", borderRadius: 999 }}
                    onClick={() => setCategory(cat)}
                  >
                    {cat}
                  </button>
                ))}
              </div>
              <div className="sb-search-input-wrap" style={{ maxWidth: 230 }}>
                <Search size={15} className="sb-search-input-icon" />
                <input
                  className="sb-input"
                  placeholder="Search templates..."
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  style={{ paddingLeft: 36, height: 34 }}
                />
              </div>
            </div>

            <div className="sb-dash-gallery-scroll">
              <div className="sb-dash-gallery">
                {filtered.map((t) => (
                  <div key={t.id} className="sb-dash-tile">
                    <TemplateMiniPreview template={t} />
                    <div className="sb-dash-tile-label">
                      <strong>{t.name}</strong>
                      <span>{t.category}</span>
                    </div>
                    <div className="sb-dash-tile-overlay">
                      <button
                        type="button"
                        className="sb-btn"
                        onClick={() => setPreviewTemplate(t)}
                      >
                        Show preview
                      </button>
                      <button
                        type="button"
                        className="sb-btn sb-btn-primary"
                        onClick={() => openSetup(t)}
                      >
                        Use template
                      </button>
                    </div>
                  </div>
                ))}
              </div>
              {filtered.length === 0 && (
                <p className="sb-settings-help" style={{ textAlign: "center", padding: 32 }}>
                  No dashboard templates match "{query}".
                </p>
              )}
            </div>

            <div className="sb-dash-gallery-footer">
              <span className="sb-settings-help" style={{ margin: 0 }}>
                {filtered.length} of {DASHBOARD_TEMPLATES.length} templates
              </span>
              <button type="button" className="sb-btn" onClick={onClose}>
                Cancel
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  );
};
