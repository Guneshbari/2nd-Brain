import { ipc } from "../api/ipc";

export interface SampleNoteDef {
  folder: string;
  fileName: string;
  content: string;
}

export const SAMPLE_VAULT_NOTES: SampleNoteDef[] = [
  {
    folder: "Sample Data",
    fileName: "Dashboard Overview.md",
    content: `---
title: Dashboard Overview
tags:
  - dashboard
  - overview
  - workspace
date: 2026-12-30
status: active
---

# Dashboard Overview

Welcome to your **2nd Brain** dashboard dataset! These notes link together so every chart, KPI, and graph node works with real local data.

- [x] Create starter sample notes
- [x] Link goals, projects, and reading notes
- [ ] Review [[Q4 Goals]] and update progress
- [ ] Check [[Project Roadmap]] milestones

## Connected Notes
- [[Q4 Goals]]
- [[Project Roadmap]]
- [[Reading Notes]]
- [[Weekly Review]]
- [[Ideas Backlog]]
`,
  },
  {
    folder: "Sample Data/Planning",
    fileName: "Q4 Goals.md",
    content: `---
title: Q4 Goals
tags:
  - goals
  - planning
  - quarterly
date: 2026-12-28
priority: high
---

# Q4 Goals

## Key Objectives
- [x] Organize local vault folders
- [x] Build interactive knowledge dashboards
- [ ] Complete [[Project Roadmap]] phase 2
- [ ] Summarize 3 books in [[Reading Notes]]

Related: [[Dashboard Overview]], [[Weekly Review]]
`,
  },
  {
    folder: "Sample Data/Planning",
    fileName: "Weekly Review.md",
    content: `---
title: Weekly Review
tags:
  - review
  - journal
  - planning
date: 2026-12-29
---

# Weekly Review

## Wins
- Consolidated notes under [[Dashboard Overview]]
- Cleaned up stale ideas in [[Ideas Backlog]]

## Next Week
- [ ] Push [[Project Roadmap]] milestones
- [ ] Revisit [[Q4 Goals]] check-in
`,
  },
  {
    folder: "Sample Data/Projects",
    fileName: "Project Roadmap.md",
    content: `---
title: Project Roadmap
tags:
  - project
  - roadmap
  - active
date: 2026-12-27
status: in-progress
---

# Project Roadmap

## Phase 1 — Foundations
- [x] Vault setup and folder hierarchy
- [x] Markdown live preview & wikilinks

## Phase 2 — Insights
- [x] Real-time dashboard visualizations
- [ ] Graph exploration and backlink audit

Links: [[Dashboard Overview]], [[Q4 Goals]], [[Ideas Backlog]]
`,
  },
  {
    folder: "Sample Data/Knowledge",
    fileName: "Reading Notes.md",
    content: `---
title: Reading Notes
tags:
  - reading
  - knowledge
  - evergreen
date: 2026-12-24
---

# Reading Notes

Key takeaways from recent reading on thinking tools and local-first software.

- Atomic notes stay easier to link over time (see [[Ideas Backlog]]).
- Periodic reviews keep [[Q4 Goals]] aligned with daily work.
- Dashboards turn raw notes into clear visual summaries via [[Dashboard Overview]].
`,
  },
  {
    folder: "Sample Data/Knowledge",
    fileName: "Ideas Backlog.md",
    content: `---
title: Ideas Backlog
tags:
  - ideas
  - backlog
  - creative
date: 2026-12-26
---

# Ideas Backlog

- [ ] Custom reading-list template in [[Reading Notes]]
- [ ] Weekly snapshot note linking to [[Weekly Review]]
- [ ] Tag-based study board for [[Project Roadmap]]
- [x] Interactive KPI dashboard from [[Dashboard Overview]]
`,
  },
];

/**
 * Seeds a compact, richly interlinked sample dataset into `Sample Data/`
 * using `ensureFolder` and `writeNoteIfMissing` so existing user notes are never overwritten.
 * Returns the number of newly created notes.
 */
export async function seedSampleDashboardData(epoch: number | null): Promise<number> {
  const folders = Array.from(new Set(SAMPLE_VAULT_NOTES.map((n) => n.folder)));
  for (const folder of folders) {
    await ipc.ensureFolder(folder, epoch);
  }
  let created = 0;
  for (const note of SAMPLE_VAULT_NOTES) {
    const relPath = `${note.folder}/${note.fileName}`;
    const didCreate = await ipc.writeNoteIfMissing(relPath, note.content, epoch);
    if (didCreate) created += 1;
  }
  await ipc.flushDeferredLinks(epoch);
  return created;
}
