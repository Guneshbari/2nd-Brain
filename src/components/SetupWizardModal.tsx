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
  const [saveGlobal, setSaveGlobal] = useState(true);
  const [inheritedGlobal, setInheritedGlobal] = useState(false);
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
    setInheritedGlobal(false);
    void Promise.all([
      ipc.setupGetState(epoch),
      typeof ipc.setupGetGlobalProfile === "function"
        ? ipc.setupGetGlobalProfile().catch(() => null)
        : Promise.resolve(null),
    ])
      .then(([res, globalRes]) => {
        if (!active) return;
        const g =
          globalRes && typeof globalRes === "object"
            ? (globalRes as {
                completed?: boolean;
                name?: string;
                role?: string;
                location?: string;
                voice?: string;
                stack?: string;
              })
            : null;
        const globalHasData = Boolean(
          g && (g.completed || g.name || g.role || g.location || g.voice || g.stack)
        );
        if (res && typeof res === "object") {
          const loaded = res as SetupState;
          setState(loaded);
          if (loaded.step > 0 && !loaded.completed) {
            setResumedStep(loaded.step);
          } else if (loaded.updatedMs === 0 && globalHasData) {
            setInheritedGlobal(true);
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

  const handleFillExampleAnswers = async () => {
    if (busy || !vault) return;
    const isBiz = state.osMode === "business";
    const filledState: SetupState = {
      ...state,
      completed: false,
      answers: {
        name: state.answers.name || "Alex Rivera",
        role: state.answers.role || (isBiz ? "Founder & COO" : "Software Engineer & Builder"),
        location: state.answers.location || "San Francisco, CA",
        pov: state.answers.pov || "Local-first tools with durable plain-text knowledge outlast cloud silos.",
        products: state.answers.products || "Product engineering, technical writing, systems design",
        promise: state.answers.promise || "Ship reliable software with clear written decisions and fast context recovery.",
        customer: state.answers.customer || (isBiz ? "Growing product teams and technical leads" : "Engineering teams and independent builders"),
        voice: state.answers.voice || "Concise, direct, evidence-first",
        positioning: state.answers.positioning || "Pragmatic systems thinker focused on clarity and longevity.",
        priorities: state.answers.priorities || "Ship v1 release\nKeep architecture docs synced with code\nRun a 5-minute weekly review",
        projects: state.answers.projects || "Core API: Stabilize schema & endpoints\nKnowledge Graph: Improve link discovery\nDesktop UI: Polish editor workflows",
        people: state.answers.people || "Maya (Design), Sam (Backend), Jordan (QA)",
        stack: state.answers.stack || "Rust, TypeScript, React, SQLite, Markdown",
        drains: state.answers.drains || "Context switching, hunting for stale decisions",
        company: state.answers.company || "Independent Studio",
        market: state.answers.market || "Developer productivity & personal knowledge",
        departments: state.answers.departments || "Engineering\nDesign\nOperations",
        stakeholders: state.answers.stakeholders || "End users, maintainers, contributors",
      },
    };
    setState(filledState);
    setError(null);
    setBusy(true);
    try {
      await ipc.setupSaveState(filledState, epoch);
      if (filledState.step === 4) {
        const p = (await ipc.setupPreviewPlan(filledState, epoch)) as SetupPlan;
        setPlan(p);
        setPreviewFile(p.files[0] ?? null);
      }
    } catch (err) {
      setError(`Failed to save example answers: ${String(err)}`);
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
      if (saveGlobal && typeof ipc.setupSaveGlobalProfile === "function") {
        await ipc.setupSaveGlobalProfile({
          osMode: state.osMode,
          profile: state.profile,
          name: state.answers.name,
          role: state.answers.role,
          location: state.answers.location,
          voice: state.answers.voice,
          stack: state.answers.stack,
          completed: true,
          updatedMs: Date.now(),
        });
      }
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
              {inheritedGlobal && resumedStep === null && (
                <div className="sb-dash-section">
                  <span className="sb-settings-help" style={{ margin: 0 }}>
                    Pre-filled from your global onboarding profile — customize freely for this vault.
                  </span>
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
                  <p className="sb-settings-help">
                    Your answers populate <code>Welcome.md</code>, <code>AGENTS.md</code>, and <code>Context/</code> automatically. Leave any field blank to skip.
                  </p>
                  <div className="sb-dash-layout">
                    <div>
                      <label className="sb-field-label" htmlFor="setup-name">Name <span style={{ color: "var(--sb-muted)", fontWeight: 400 }}>→ Welcome.md</span></label>
                      <input id="setup-name" className="sb-input" placeholder="e.g. Gunesh" value={state.answers.name} onChange={(e) => setAnswer("name", e.target.value)} />
                    </div>
                    <div>
                      <label className="sb-field-label" htmlFor="setup-role">Role / Title <span style={{ color: "var(--sb-muted)", fontWeight: 400 }}>→ Context/{isBusiness ? "operator" : "me"}.md</span></label>
                      <input id="setup-role" className="sb-input" placeholder="e.g. Software Engineer, Founder, Researcher" value={state.answers.role} onChange={(e) => setAnswer("role", e.target.value)} />
                    </div>
                    {isBusiness && (
                      <div>
                        <label className="sb-field-label" htmlFor="setup-company">Company / Team <span style={{ color: "var(--sb-muted)", fontWeight: 400 }}>→ Context/organization.md</span></label>
                        <input id="setup-company" className="sb-input" placeholder="e.g. Acme Labs" value={state.answers.company} onChange={(e) => setAnswer("company", e.target.value)} />
                      </div>
                    )}
                    <div>
                      <label className="sb-field-label" htmlFor="setup-location">Location / Timezone</label>
                      <input id="setup-location" className="sb-input" placeholder="e.g. Mumbai, IST" value={state.answers.location} onChange={(e) => setAnswer("location", e.target.value)} />
                    </div>
                  </div>
                  <div>
                    <label className="sb-field-label" htmlFor="setup-pov">Mission / Point of view <span style={{ color: "var(--sb-muted)", fontWeight: 400 }}>→ Welcome.md quote</span></label>
                    <textarea id="setup-pov" className="sb-textarea" rows={2} placeholder="What principle or goal guides your work?" value={state.answers.pov} onChange={(e) => setAnswer("pov", e.target.value)} />
                  </div>
                  <div>
                    <label className="sb-field-label" htmlFor="setup-products">What you build / focus areas <span style={{ color: "var(--sb-muted)", fontWeight: 400 }}>→ Context/services.md</span></label>
                    <textarea id="setup-products" className="sb-textarea" rows={2} placeholder="Products, services, courses, or topics you focus on" value={state.answers.products} onChange={(e) => setAnswer("products", e.target.value)} />
                  </div>
                  <div>
                    <label className="sb-field-label" htmlFor="setup-promise">Core problems you solve / promise <span style={{ color: "var(--sb-muted)", fontWeight: 400 }}>→ Context/pain-points.md</span></label>
                    <textarea id="setup-promise" className="sb-textarea" rows={2} placeholder="What outcome do people count on you for?" value={state.answers.promise} onChange={(e) => setAnswer("promise", e.target.value)} />
                  </div>
                </>
              )}

              {state.step === 2 && (
                <>
                  <h2 className="sb-settings-heading">Audience, Voice &amp; Priorities</h2>
                  <p className="sb-settings-help">
                    Helps structure your <code>Weekly review</code>, daily focus checklist, and <code>AGENTS.md</code> writing style.
                  </p>
                  <div>
                    <label className="sb-field-label" htmlFor="setup-customer">Audience / Customers <span style={{ color: "var(--sb-muted)", fontWeight: 400 }}>→ Context/icp.md</span></label>
                    <textarea id="setup-customer" className="sb-textarea" rows={2} placeholder="Who is your work or writing for?" value={state.answers.customer} onChange={(e) => setAnswer("customer", e.target.value)} />
                  </div>
                  {isBusiness && (
                    <div className="sb-dash-layout">
                      <div>
                        <label className="sb-field-label" htmlFor="setup-market">Market / Industry <span style={{ color: "var(--sb-muted)", fontWeight: 400 }}>→ Context/market.md</span></label>
                        <input id="setup-market" className="sb-input" placeholder="e.g. B2B developer tools" value={state.answers.market} onChange={(e) => setAnswer("market", e.target.value)} />
                      </div>
                      <div>
                        <label className="sb-field-label" htmlFor="setup-stakeholders">Key stakeholders <span style={{ color: "var(--sb-muted)", fontWeight: 400 }}>→ Context/stakeholders.md</span></label>
                        <input id="setup-stakeholders" className="sb-input" placeholder="e.g. Founders, clients, partners" value={state.answers.stakeholders} onChange={(e) => setAnswer("stakeholders", e.target.value)} />
                      </div>
                    </div>
                  )}
                  <div className="sb-dash-layout">
                    <div>
                      <label className="sb-field-label" htmlFor="setup-voice">Writing voice &amp; tone <span style={{ color: "var(--sb-muted)", fontWeight: 400 }}>→ AGENTS.md</span></label>
                      <input id="setup-voice" className="sb-input" placeholder="e.g. Concise, direct, practical" value={state.answers.voice} onChange={(e) => setAnswer("voice", e.target.value)} />
                    </div>
                    <div>
                      <label className="sb-field-label" htmlFor="setup-positioning">Positioning <span style={{ color: "var(--sb-muted)", fontWeight: 400 }}>→ Context/brand.md</span></label>
                      <input id="setup-positioning" className="sb-input" placeholder="How do you want to stand out?" value={state.answers.positioning} onChange={(e) => setAnswer("positioning", e.target.value)} />
                    </div>
                  </div>
                  <div>
                    <label className="sb-field-label" htmlFor="setup-priorities">Current priorities (one per line) <span style={{ color: "var(--sb-muted)", fontWeight: 400 }}>→ Welcome.md, Daily note, Weekly review</span></label>
                    <textarea id="setup-priorities" className="sb-textarea" rows={3} placeholder={"Launch v1 release\nOrganize research notes\nBuild a weekly review habit"} value={state.answers.priorities} onChange={(e) => setAnswer("priorities", e.target.value)} />
                  </div>
                </>
              )}

              {state.step === 3 && (
                <>
                  <h2 className="sb-settings-heading">Projects, People &amp; Workflows</h2>
                  <p className="sb-settings-help">
                    Each project gets its own folder and README linked straight from <code>Welcome.md</code>, <code>Weekly review.md</code>, and today&apos;s daily note.
                  </p>
                  <div>
                    <label className="sb-field-label" htmlFor="setup-projects">Active projects (one per line, optional <code>: description</code>)</label>
                    <textarea id="setup-projects" className="sb-textarea" rows={3} placeholder={"Website Redesign: Refresh landing page copy\nResearch Paper: Literature review & outline"} value={state.answers.projects} onChange={(e) => setAnswer("projects", e.target.value)} />
                  </div>
                  {isBusiness && (
                    <div>
                      <label className="sb-field-label" htmlFor="setup-depts">Departments (one per line)</label>
                      <textarea id="setup-depts" className="sb-textarea" rows={2} placeholder={"Engineering\nMarketing"} value={state.answers.departments} onChange={(e) => setAnswer("departments", e.target.value)} />
                    </div>
                  )}
                  <div>
                    <label className="sb-field-label" htmlFor="setup-people">People / Collaborators <span style={{ color: "var(--sb-muted)", fontWeight: 400 }}>→ Context/team.md, Meeting notes</span></label>
                    <textarea id="setup-people" className="sb-textarea" rows={2} placeholder="Comma-separated or one per line, e.g. Maya (Design), Sam (Backend)" value={state.answers.people} onChange={(e) => setAnswer("people", e.target.value)} />
                  </div>
                  <div>
                    <label className="sb-field-label" htmlFor="setup-stack">Tools &amp; stack <span style={{ color: "var(--sb-muted)", fontWeight: 400 }}>→ AGENTS.md, Reading list</span></label>
                    <textarea id="setup-stack" className="sb-textarea" rows={2} placeholder="e.g. Rust, TypeScript, React, SQLite, Linear" value={state.answers.stack} onChange={(e) => setAnswer("stack", e.target.value)} />
                  </div>
                  <div>
                    <label className="sb-field-label" htmlFor="setup-drains">Repetitive workflows to simplify <span style={{ color: "var(--sb-muted)", fontWeight: 400 }}>→ Ideas inbox</span></label>
                    <textarea id="setup-drains" className="sb-textarea" rows={2} placeholder="What slows you down each week?" value={state.answers.drains} onChange={(e) => setAnswer("drains", e.target.value)} />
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
                        <input type="checkbox" checked={saveGlobal} onChange={(e) => setSaveGlobal(e.target.checked)} />
                        Save identity defaults (name, role, location, voice, stack &amp; mode) as my global profile for future vaults
                      </label>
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
                title="Fill only empty fields with realistic example answers"
                onClick={() => void handleFillExampleAnswers()}
              >
                <Sparkles size={15} /> Fill example answers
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
