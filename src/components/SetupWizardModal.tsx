import React, { useEffect, useState } from "react";
import { Check, ChevronLeft, ChevronRight, FolderPlus, Sparkles, X } from "lucide-react";
import { ipc } from "../api/ipc";
import { recordWorkspaceUpdate } from "../lib/workspaceUpdates";
import { useAppState } from "../state/appStore";

interface SetupAnswers {
  name: string;
  role: string;
  location: string;
  pov: string;
  products: string;
  promise: string;
  customer: string;
  voice: string;
  positioning: string;
  priorities: string;
  projects: string;
  people: string;
  stack: string;
  drains: string;
  company: string;
  market: string;
  departments: string;
  stakeholders: string;
}

interface SetupState {
  osMode: "professional" | "business";
  profile: string;
  step: number;
  completed: boolean;
  updatedMs: number;
  answers: SetupAnswers;
  customFolders: string[];
}

interface SetupFilePreview {
  relPath: string;
  content: string;
  exists: boolean;
  action: string;
}

interface SetupPlan {
  osMode: string;
  folders: string[];
  files: SetupFilePreview[];
  conflicts: number;
}

interface SetupApplyResult {
  createdFolders: string[];
  createdFiles: string[];
  updatedFiles: string[];
  skippedFiles: string[];
}

const EMPTY_ANSWERS: SetupAnswers = {
  name: "",
  role: "",
  location: "",
  pov: "",
  products: "",
  promise: "",
  customer: "",
  voice: "",
  positioning: "",
  priorities: "",
  projects: "",
  people: "",
  stack: "",
  drains: "",
  company: "",
  market: "",
  departments: "",
  stakeholders: "",
};

const PROFILES: Array<{ id: string; label: string; mode: "professional" | "business"; desc: string }> = [
  { id: "professional", label: "Solopreneurs / Professionals", mode: "professional", desc: "Blends work and personal for founders, freelancers, and consultants." },
  { id: "business", label: "Business / Teams", mode: "business", desc: "Org structure with departments, team profiles, onboarding, and SOPs." },
  { id: "personal", label: "Personal", mode: "professional", desc: "Lightweight personal knowledge base, notes, and goals." },
  { id: "student", label: "Student", mode: "professional", desc: "Courses, research notes, reading lists, and exams." },
  { id: "developer", label: "Developer", mode: "professional", desc: "Architecture notes, debugging logs, snippets, and side projects." },
  { id: "custom", label: "Custom", mode: "professional", desc: "Start with core folders and customize every section." },
];

const STEPS = ["Mode", "You & Focus", "Audience & Voice", "Projects & Stack", "Preview & Apply"];

export const SetupWizardModal: React.FC<{ open: boolean; onClose: () => void }> = ({
  open,
  onClose,
}) => {
  const { vault, refreshTree } = useAppState();
  const epoch = vault?.epoch ?? null;

  const [state, setState] = useState<SetupState>({
    osMode: "professional",
    profile: "professional",
    step: 0,
    completed: false,
    updatedMs: 0,
    answers: EMPTY_ANSWERS,
    customFolders: [],
  });
  const [plan, setPlan] = useState<SetupPlan | null>(null);
  const [previewFile, setPreviewFile] = useState<SetupFilePreview | null>(null);
  const [overwrite, setOverwrite] = useState(false);
  const [loading, setLoading] = useState(false);
  const [resumedStep, setResumedStep] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<SetupApplyResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open || !vault) return;
    let active = true;
    setLoading(true);
    setError(null);
    setResult(null);
    setResumedStep(null);
    void ipc
      .setupGetState(epoch)
      .then((res) => {
        if (!active) return;
        if (res && typeof res === "object") {
          const loaded = res as SetupState;
          setState(loaded);
          if (loaded.step > 0 && !loaded.completed) {
            setResumedStep(loaded.step);
          }
        }
      })
      .catch((err) => {
        if (!active) return;
        setError(`Failed to load saved setup state: ${String(err)}`);
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [open, vault, epoch]);

  useEffect(() => {
    if (!open || state.step !== 4 || !vault) return;
    void ipc
      .setupPreviewPlan(state, epoch)
      .then((p) => {
        const parsed = p as SetupPlan;
        setPlan(parsed);
        setPreviewFile(parsed.files[0] ?? null);
      })
      .catch((err) => setError(String(err)));
  }, [open, state, vault, epoch]);

  const handleRunDemoSetup = async () => {
    if (busy || !vault) return;
    const demoState: SetupState = {
      ...state,
      osMode: "professional",
      profile: "developer",
      step: 4,
      completed: false,
      answers: {
        name: state.answers.name || "Alex Rivera",
        role: state.answers.role || "Principal Software Engineer",
        location: state.answers.location || "San Francisco, CA",
        pov: state.answers.pov || "Local-first tools with durable plain-text knowledge outlast cloud silos.",
        products: state.answers.products || "2nd Brain Knowledge OS, Developer CLI",
        promise: state.answers.promise || "Ship reliable software with clear written decisions and fast context recovery.",
        customer: state.answers.customer || "Engineering teams and independent builders",
        voice: state.answers.voice || "Concise, direct, evidence-first",
        positioning: state.answers.positioning || "Pragmatic systems architect focused on clarity and longevity.",
        priorities: state.answers.priorities || "Ship v1 release, Keep docs synced with code, Automate weekly reviews",
        projects: state.answers.projects || "Core API, Knowledge Graph, Desktop UI",
        people: state.answers.people || "Maya (Design), Sam (Backend), Jordan (QA)",
        stack: state.answers.stack || "Rust, TypeScript, React, SQLite, Markdown",
        drains: state.answers.drains || "Context switching, hunting for stale decisions",
        company: state.answers.company || "Independent Studio",
        market: state.answers.market || "Developer productivity & personal knowledge",
        departments: state.answers.departments || "Engineering, Design, Operations",
        stakeholders: state.answers.stakeholders || "End users, maintainers, contributors",
      },
      customFolders: Array.from(
        new Set([
          ...state.customFolders,
          "Projects",
          "Daily",
          "Knowledge",
          "People",
          "Research",
        ])
      ),
    };
    setState(demoState);
    setError(null);
    setBusy(true);
    try {
      await ipc.setupSaveState(demoState, epoch);
      const p = (await ipc.setupPreviewPlan(demoState, epoch)) as SetupPlan;
      setPlan(p);
      setPreviewFile(p.files[0] ?? null);
    } catch (err) {
      setError(`Failed to generate demo setup preview: ${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  if (!open) return null;

  const setAnswer = (key: keyof SetupAnswers, value: string) =>
    setState((prev) => ({ ...prev, answers: { ...prev.answers, [key]: value } }));

  const goStep = async (next: number) => {
    const updated = { ...state, step: Math.max(0, Math.min(STEPS.length - 1, next)) };
    setState(updated);
    if (vault) {
      try {
        await ipc.setupSaveState(updated, epoch);
      } catch (err) {
        setError(`Failed to save setup progress: ${String(err)}`);
      }
    }
  };

  const resetSetup = async () => {
    const fresh: SetupState = {
      osMode: "professional",
      profile: "professional",
      step: 0,
      completed: false,
      updatedMs: 0,
      answers: EMPTY_ANSWERS,
      customFolders: [],
    };
    setState(fresh);
    setResumedStep(null);
    setOverwrite(false);
    setError(null);
    if (vault) {
      await ipc.setupSaveState(fresh, epoch).catch(() => null);
    }
  };

  const handleApply = async () => {
    if (!vault || busy) return;
    setBusy(true);
    setError(null);
    try {
      const res = (await ipc.setupApplyPlan(state, overwrite, epoch)) as SetupApplyResult;
      setResult(res);
      await refreshTree();
      recordWorkspaceUpdate(
        {
          kind: "success",
          title: "Workspace setup complete",
          detail: `Created ${res.createdFiles.length} files, skipped ${res.skippedFiles.length} existing.`,
        },
        vault.path
      );
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const isBusiness = state.osMode === "business";

  return (
    <div className="sb-backdrop" role="dialog" aria-modal="true" aria-label="Knowledge Workspace Setup">
      <div className="sb-dialog sb-dialog-wide">
        <div className="sb-dialog-header">
          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <Sparkles size={19} style={{ color: "var(--sb-accent)" }} />
            <h3 className="sb-dialog-title">Knowledge Workspace Setup</h3>
          </div>
          <button type="button" className="sb-icon-btn sb-dialog-close" aria-label="Close" onClick={onClose}>
            <X size={19} />
          </button>
        </div>

        <nav className="sb-pref-tabs" aria-label="Setup steps">
          {STEPS.map((label, idx) => (
            <button
              key={label}
              type="button"
              className={`sb-pref-tab${state.step === idx ? " active" : ""}`}
              onClick={() => void goStep(idx)}
            >
              <span>{idx + 1}. {label}</span>
            </button>
          ))}
        </nav>

        <div className="sb-settings-pane">
          {loading ? (
            <p className="sb-settings-help" style={{ margin: 0 }}>Loading saved setup state...</p>
          ) : result ? (
            <div className="sb-settings-stack">
              <div className="sb-success-banner">
                <strong>Workspace initialized!</strong> Created {result.createdFolders.length} folders,{" "}
                {result.createdFiles.length} new files, updated {result.updatedFiles.length}, skipped{" "}
                {result.skippedFiles.length} existing files.
              </div>
              {result.createdFiles.length > 0 && (
                <div>
                  <span className="sb-section-label">Created files</span>
                  <div className="sb-mono-path">{result.createdFiles.join(" · ")}</div>
                </div>
              )}
              {result.updatedFiles.length > 0 && (
                <div>
                  <span className="sb-section-label">Updated files (backup saved in Trash)</span>
                  <div className="sb-mono-path">{result.updatedFiles.join(" · ")}</div>
                </div>
              )}
              {result.skippedFiles.length > 0 && (
                <div>
                  <span className="sb-section-label">Skipped existing files</span>
                  <div className="sb-mono-path">{result.skippedFiles.join(" · ")}</div>
                </div>
              )}
              <button type="button" className="sb-btn sb-btn-primary" style={{ alignSelf: "flex-start" }} onClick={onClose}>
                <Check size={15} /> Done
              </button>
            </div>
          ) : (
            <div className="sb-settings-stack">
              {resumedStep !== null && (
                <div className="sb-dash-section" style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12 }}>
                  <span className="sb-settings-help" style={{ margin: 0 }}>
                    Resumed interrupted setup at step {resumedStep + 1} ({STEPS[resumedStep]}).
                  </span>
                  <button type="button" className="sb-btn" onClick={() => void resetSetup()}>
                    Start over
                  </button>
                </div>
              )}
              {state.step === 0 && (
                <>
                  <h2 className="sb-settings-heading">Choose your workspace mode</h2>
                  <p className="sb-settings-help">
                    Pick a profile to tailor your folder structure and starter guides. Every step below is optional and resumable.
                  </p>
                  <div className="sb-font-picker-grid" style={{ gridTemplateColumns: "repeat(auto-fill, minmax(230px, 1fr))" }}>
                    {PROFILES.map((p) => (
                      <button
                        key={p.id}
                        type="button"
                        className={`sb-font-option${state.profile === p.id ? " active" : ""}`}
                        onClick={() => setState((prev) => ({ ...prev, profile: p.id, osMode: p.mode }))}
                      >
                        <strong>{p.label}</strong>
                        <span className="sb-font-option-sample">{p.desc}</span>
                      </button>
                    ))}
                  </div>
                </>
              )}

              {state.step === 1 && (
                <>
                  <h2 className="sb-settings-heading">{isBusiness ? "You & Company" : "You & Focus"}</h2>
                  <p className="sb-settings-help">Share whatever helps personalize your context files. Leave blank to skip.</p>
                  <div className="sb-dash-layout">
                    <div>
                      <label className="sb-field-label" htmlFor="setup-name">Name</label>
                      <input id="setup-name" className="sb-input" value={state.answers.name} onChange={(e) => setAnswer("name", e.target.value)} />
                    </div>
                    <div>
                      <label className="sb-field-label" htmlFor="setup-role">Role / Title</label>
                      <input id="setup-role" className="sb-input" value={state.answers.role} onChange={(e) => setAnswer("role", e.target.value)} />
                    </div>
                    {isBusiness && (
                      <div>
                        <label className="sb-field-label" htmlFor="setup-company">Company / Team</label>
                        <input id="setup-company" className="sb-input" value={state.answers.company} onChange={(e) => setAnswer("company", e.target.value)} />
                      </div>
                    )}
                    <div>
                      <label className="sb-field-label" htmlFor="setup-location">Location</label>
                      <input id="setup-location" className="sb-input" value={state.answers.location} onChange={(e) => setAnswer("location", e.target.value)} />
                    </div>
                  </div>
                  <div>
                    <label className="sb-field-label" htmlFor="setup-pov">Origin / Mission / Point of view</label>
                    <textarea id="setup-pov" className="sb-textarea" rows={3} value={state.answers.pov} onChange={(e) => setAnswer("pov", e.target.value)} />
                  </div>
                  <div>
                    <label className="sb-field-label" htmlFor="setup-products">Offerings / Focus areas</label>
                    <textarea id="setup-products" className="sb-textarea" rows={2} value={state.answers.products} onChange={(e) => setAnswer("products", e.target.value)} />
                  </div>
                </>
              )}

              {state.step === 2 && (
                <>
                  <h2 className="sb-settings-heading">Audience, Voice & Priorities</h2>
                  <div>
                    <label className="sb-field-label" htmlFor="setup-customer">Audience / Customers / Stakeholders</label>
                    <textarea id="setup-customer" className="sb-textarea" rows={2} value={state.answers.customer} onChange={(e) => setAnswer("customer", e.target.value)} />
                  </div>
                  <div>
                    <label className="sb-field-label" htmlFor="setup-voice">Writing voice & tone</label>
                    <textarea id="setup-voice" className="sb-textarea" rows={2} value={state.answers.voice} onChange={(e) => setAnswer("voice", e.target.value)} />
                  </div>
                  <div>
                    <label className="sb-field-label" htmlFor="setup-priorities">Current priorities / OKRs</label>
                    <textarea id="setup-priorities" className="sb-textarea" rows={3} value={state.answers.priorities} onChange={(e) => setAnswer("priorities", e.target.value)} />
                  </div>
                </>
              )}

              {state.step === 3 && (
                <>
                  <h2 className="sb-settings-heading">Projects, People & Workflows</h2>
                  <div>
                    <label className="sb-field-label" htmlFor="setup-projects">Active projects (one per line)</label>
                    <textarea id="setup-projects" className="sb-textarea" rows={3} placeholder="Website Redesign&#10;Research Paper" value={state.answers.projects} onChange={(e) => setAnswer("projects", e.target.value)} />
                  </div>
                  {isBusiness && (
                    <div>
                      <label className="sb-field-label" htmlFor="setup-depts">Departments (one per line)</label>
                      <textarea id="setup-depts" className="sb-textarea" rows={2} placeholder="Engineering&#10;Marketing" value={state.answers.departments} onChange={(e) => setAnswer("departments", e.target.value)} />
                    </div>
                  )}
                  <div>
                    <label className="sb-field-label" htmlFor="setup-people">People / Team</label>
                    <textarea id="setup-people" className="sb-textarea" rows={2} value={state.answers.people} onChange={(e) => setAnswer("people", e.target.value)} />
                  </div>
                  <div>
                    <label className="sb-field-label" htmlFor="setup-stack">Tools & stack</label>
                    <textarea id="setup-stack" className="sb-textarea" rows={2} value={state.answers.stack} onChange={(e) => setAnswer("stack", e.target.value)} />
                  </div>
                  <div>
                    <label className="sb-field-label" htmlFor="setup-drains">Repetitive workflows to automate</label>
                    <textarea id="setup-drains" className="sb-textarea" rows={2} value={state.answers.drains} onChange={(e) => setAnswer("drains", e.target.value)} />
                  </div>
                </>
              )}

              {state.step === 4 && (
                <>
                  <h2 className="sb-settings-heading">Preview & Apply</h2>
                  {plan && (
                    <>
                      <p className="sb-settings-help">
                        {plan.folders.length} folders · {plan.files.length} files · {plan.conflicts} existing conflicts detected.
                      </p>
                      {plan.conflicts > 0 && (
                        <div className="sb-error-banner">
                          {plan.conflicts} existing file(s) conflict with this plan. They will be skipped unless you explicitly opt in to overwrite below.
                        </div>
                      )}
                      <div>
                        <span className="sb-section-label">Folders to ensure</span>
                        <div className="sb-mono-path">{plan.folders.join(" · ")}</div>
                      </div>
                      <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: "var(--sb-text-sm)", cursor: "pointer" }}>
                        <input type="checkbox" checked={overwrite} onChange={(e) => setOverwrite(e.target.checked)} />
                        Overwrite existing conflicting files (creates a Trash recovery copy first)
                      </label>
                      <div className="sb-dash-layout">
                        <div className="sb-settings-list" style={{ maxHeight: 280, overflowY: "auto" }}>
                          {plan.files.map((f) => {
                            const actionLabel = f.exists ? (overwrite ? "overwrite" : "skip") : "create";
                            return (
                              <button
                                key={f.relPath}
                                type="button"
                                className={`sb-tree-row${previewFile?.relPath === f.relPath ? " active" : ""}`}
                                onClick={() => setPreviewFile(f)}
                              >
                                <FolderPlus size={14} style={{ flexShrink: 0 }} />
                                <span className="sb-tree-label">{f.relPath}</span>
                                <span
                                  style={{
                                    fontSize: 12,
                                    color: f.exists
                                      ? overwrite
                                        ? "var(--sb-danger)"
                                        : "var(--sb-warning)"
                                      : "var(--sb-folder-2)",
                                  }}
                                >
                                  {actionLabel}
                                </span>
                              </button>
                            );
                          })}
                        </div>
                        <pre className="sb-mono-box" style={{ maxHeight: 280, overflow: "auto", margin: 0 }}>
                          {previewFile ? previewFile.content : "Select a file to preview"}
                        </pre>
                      </div>
                    </>
                  )}
                </>
              )}

              {error && <div className="sb-error-banner">{error}</div>}
            </div>
          )}
        </div>

        {!result && (
          <div className="sb-dash-gallery-footer">
            <button
              type="button"
              className="sb-btn"
              disabled={state.step === 0}
              onClick={() => void goStep(state.step - 1)}
            >
              <ChevronLeft size={15} /> Back
            </button>
            <div style={{ display: "flex", gap: 8 }}>
              <button
                type="button"
                className="sb-btn"
                disabled={busy}
                onClick={() => void handleRunDemoSetup()}
              >
                <Sparkles size={15} /> Load Demo Workspace
              </button>
              <button type="button" className="sb-btn" onClick={onClose}>
                Save &amp; finish later
              </button>
              {state.step < STEPS.length - 1 ? (
                <button type="button" className="sb-btn sb-btn-primary" onClick={() => void goStep(state.step + 1)}>
                  Next <ChevronRight size={15} />
                </button>
              ) : (
                <button type="button" className="sb-btn sb-btn-primary" disabled={busy} onClick={() => void handleApply()}>
                  <Check size={15} /> {busy ? "Applying..." : "Apply setup"}
                </button>
              )}
            </div>
          </div>
        )}
      </div>
    </div>
  );
};
