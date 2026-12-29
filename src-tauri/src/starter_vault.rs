use std::path::Path;

const STARTER_FILES: &[(&str, &str)] = &[
    (
        "Welcome.md",
        r#"# Welcome

2nd Brain is your **local-first second brain**: notes that live as plain Markdown files on your own computer.

What makes it different:

- **Your files, your disk.** Every note is a real `.md` file in this folder. No lock-in. Open them in any editor, back them up, sync them however you like.
- **Write together, live.** Turn on sync to collaborate with teammates at the same time with CRDT merges and folder-level permissions.
- **Your AI can edit too.** Connect an assistant over MCP or open this folder in coding assistants like Claude Code or Codex.

Most tools give you one of these. 2nd Brain is the bridge between all three.

## Start here

- [[How 2nd Brain works]]: a two-minute tour of the essentials.
- [[The graph view]]: see how these notes connect.
- [[AGENTS]]: how an AI assistant should work in this vault.

These starter notes are already linked together, which is why your graph isn't empty. Delete them whenever you like. This is your space.

Happy writing!
"#,
    ),
    (
        "AGENTS.md",
        r#"---
type: index
status: active
tags:
  - agents
  - index
---

# AGENTS

Root guide for AI assistants working inside this vault.

## Folder map

- `Concepts/` — Evergreen ideas explaining how the vault works. See [[Concepts/AGENTS]].
- `Examples/` — Sample notes you can edit, expand, or delete. See [[Examples/AGENTS]].
- `Getting Started/` — Tours and workflows for humans and agents. See [[Getting Started/AGENTS]].

## Working rules

- Keep notes as plain Markdown with descriptive filenames.
- Connect related ideas with `[[wikilinks]]`.
- Never delete user notes unless explicitly asked.
- Start with [[Welcome]] if you are new to this vault.
"#,
    ),
    (
        "Concepts/AGENTS.md",
        r#"---
type: index
status: active
tags:
  - concepts
  - guide
---

# AGENTS

Short explanations of one idea each: how notes, links and the graph fit together. Flat folder of atomic notes (no subfolders).

## Notes

| File | That idea |
|---|---|
| [[Local-first notes]] | Your files live on your device; sync is optional |
| [[Wikilinks and backlinks]] | Linking notes, and the links that point back |
| [[Maps of Content]] | Hand-made index notes for a topic |
| [[Atomic notes]] | One idea per note, so ideas recombine |
| [[Daily notes]] | One page per day as a log and landing spot |
| [[The graph view]] | Seeing every note and link as a map |

## Rules

- New concept — one idea per note, titled as the idea itself, plus a row in the table above.
- Explain the idea in a few short paragraphs and link at least one related note.
- No stubs, no project tasks — those belong in `Examples/`.
- **Keep this index current:** when a note is added, renamed or removed, update the table.
"#,
    ),
    (
        "Concepts/The graph view.md",
        r#"# The graph view

The **graph** draws every note as a node and every [[Wikilinks and backlinks]] connection as an edge.

It's a fast way to see your thinking: clusters are topics, hubs are your [[Maps of Content]], and lonely notes are notes worth linking. The vault you're reading now is why your graph isn't empty. Back to [[Welcome]].
"#,
    ),
    (
        "Concepts/Daily notes.md",
        r#"# Daily notes

A **daily note** is one page per day: a log, a scratchpad, a landing spot for whatever comes up. Link out from it liberally with [[Wikilinks and backlinks]].

Pair it with a [[Weekly review]]: daily notes capture the stream, the weekly review distills durable [[Atomic notes]].
"#,
    ),
    (
        "Concepts/Atomic notes.md",
        r#"# Atomic notes

An **atomic note** holds one idea, titled so you can link to it later. Small notes recombine; one idea can support many others through [[Wikilinks and backlinks]].

It's the core habit from [[How to Take Smart Notes]]. Capture rough thoughts in your [[Ideas inbox]], then split them into atomic notes. Gather related ones under [[Maps of Content]].
"#,
    ),
    (
        "Concepts/Maps of Content.md",
        r#"# Maps of Content

A **Map of Content (MOC)** is a note that links to a cluster of related notes: a table of contents you write by hand. Use one whenever a topic grows past a few notes.

They pair naturally with [[Wikilinks and backlinks]]: the MOC links out, the backlinks point home. Each folder's `AGENTS.md` index does a similar job for your AI: a table of everything in that folder. See also [[Atomic notes]].
"#,
    ),
    (
        "Concepts/Local-first notes.md",
        r#"# Local-first notes

**Local-first** means the source of truth lives on your device, not a server. Your notes are plain `.md` files you fully own. They work offline, open in any editor, and sync only when you choose.

Syncing is additive, not a dependency: turn it on for [[Collaborating with your team]], turn it off and everything still works. This is the foundation the rest of [[How 2nd Brain works]] builds on.
"#,
    ),
    (
        "Concepts/Wikilinks and backlinks.md",
        r#"# Wikilinks and backlinks

A **wikilink** connects one note to another: write `[[Atomic notes]]` and it becomes a link. The note you link to automatically gains a **backlink**: a list of everything pointing at it.

Links are the real structure of a vault (folders are secondary). You can see them visually in [[The graph view]], and curate them by hand with [[Maps of Content]].
"#,
    ),
    (
        "Examples/AGENTS.md",
        r#"---
type: index
status: active
tags:
  - examples
  - guide
---

# AGENTS

Sample working notes that show how real work lives in a vault: a reading book, a project, a meeting, an inbox and a weekly review. Replace them with your own whenever you are ready.

## Notes

| File | What it shows |
|---|---|
| [[Reading list]] | A living list of books, each becoming its own note |
| [[How to Take Smart Notes]] | Notes on one book, written as linked ideas |
| [[Website launch]] | A small project with milestones as tasks |
| [[Meeting notes]] | Attendees, decisions and action items |
| [[Ideas inbox]] | One place to capture raw thoughts fast |
| [[Weekly review]] | A short checklist to keep the vault tidy |

## Rules

- New working note — descriptive filename and a row in the table above.
- Date-stamped notes such as meetings are named `YYYY-MM-DD Topic.md`, using today's actual date.
- Write tasks as `- [ ]` checkboxes inside the note they belong to.
- **Keep this index current:** when a note is added, renamed or removed, update the table.
"#,
    ),
    (
        "Examples/Weekly review.md",
        r#"# Weekly review

A five-minute ritual to keep the vault (and your head) tidy.

## Checklist

- [ ] Empty the [[Ideas inbox]] into [[Atomic notes]]
- [ ] Skim this week's [[Daily notes]]
- [ ] Update project notes like [[Website launch]]
- [ ] Prune or link any lonely notes in [[The graph view]]

Start from [[Welcome]] and follow the links.
"#,
    ),
    (
        "Examples/Website launch.md",
        r#"# Website launch

A tiny project note, to show how work lives in the vault.

## Milestones

- [x] Finalise copy
- [ ] Design review (notes in [[Meeting notes]])
- [ ] Ship

Progress gets summarised in the [[Weekly review]]; coordinate with the team via [[Collaborating with your team]].
"#,
    ),
    (
        "Examples/Reading list.md",
        r#"# Reading list

A living list. Each book becomes its own note once you start taking [[Atomic notes]] from it.

- [[How to Take Smart Notes]] by Sönke Ahrens (reading)
- Building a Second Brain by Tiago Forte (next)
- How to Read a Book by Adler & Van Doren (someday)

New ideas from what you read land in the [[Ideas inbox]].
"#,
    ),
    (
        "Examples/Ideas inbox.md",
        r#"# Ideas inbox

One place to capture raw thoughts fast before sorting them into [[Atomic notes]] during your [[Weekly review]].

- Draft a short note on [[Local-first notes]]
- Organize book highlights from [[Reading list]]
"#,
    ),
    (
        "Examples/Meeting notes.md",
        r#"# Meeting notes

Sample meeting note showing attendees, decisions, and action items.

## Attendees

- Product
- Engineering

## Decisions

- Keep Markdown files local-first on disk (see [[Local-first notes]]).
- Ship the [[Website launch]] milestone checklist this week.

## Action items

- [ ] Review [[Keyboard shortcuts]] for quick capture
"#,
    ),
    (
        "Examples/How to Take Smart Notes.md",
        r#"# How to Take Smart Notes

Notes on Sönke Ahrens's book, written as linked ideas.

- Write [[Atomic notes]] so each note can be reused in many contexts.
- Link ideas together with [[Wikilinks and backlinks]].
- Collect clusters into [[Maps of Content]] when a topic matures.

Back to [[Reading list]].
"#,
    ),
    (
        "Getting Started/AGENTS.md",
        r#"---
type: index
status: active
tags:
  - getting-started
  - guide
---

# AGENTS

Orientation notes for people and AI assistants using this vault.

## Notes

| File | What it covers |
|---|---|
| [[How 2nd Brain works]] | Two-minute overview of local-first notes, graph, and agents |
| [[Keyboard shortcuts]] | Essential shortcuts for fast navigation |
| [[Working with your AI]] | Using MCP and coding assistants safely with this vault |
| [[Collaborating with your team]] | Optional sync, live editing, and permissions |
"#,
    ),
    (
        "Getting Started/How 2nd Brain works.md",
        r#"# How 2nd Brain works

2nd Brain stores every note as plain Markdown inside this folder and indexes titles, tags, headings, and [[Wikilinks and backlinks]] in a local SQLite FTS5 database.

## Core pillars

- [[Local-first notes]] — your files stay on disk, offline-ready.
- [[The graph view]] — explore how concepts connect.
- [[Keyboard shortcuts]] — jump anywhere in milliseconds.
- [[Working with your AI]] — let assistants read and update your vault.
- [[Collaborating with your team]] — optional sync when you need it.
"#,
    ),
    (
        "Getting Started/Keyboard shortcuts.md",
        r#"# Keyboard shortcuts

- `Ctrl/Cmd + K` — Open the command palette and quick jump.
- `Ctrl/Cmd + N` — Create a new note.
- `Ctrl/Cmd + S` — Save the current note immediately.
- `Esc` — Close dialogs and popovers.

See [[The graph view]] and [[How 2nd Brain works]] for more.
"#,
    ),
    (
        "Getting Started/Working with your AI.md",
        r#"# Working with your AI

2nd Brain keeps your vault structured for coding assistants like Claude Code and Codex.

Every assistant should start from the `AGENTS.md` file at the root of the vault. Each folder has its own `AGENTS.md` that indexes the notes inside it.

Good first tasks: turn your [[Ideas inbox]] into [[Atomic notes]], or draft a [[Weekly review]]. Back to [[How 2nd Brain works]].
"#,
    ),
    (
        "Getting Started/Collaborating with your team.md",
        r#"# Collaborating with your team

Turn on sync when you are ready to share this vault across devices and teammates.

- Keep working offline with [[Local-first notes]].
- Edits merge safely using Yjs CRDT state.
- Configure permissions per folder when using a compatible sync server.

See [[Working with your AI]] and [[How 2nd Brain works]].
"#,
    ),
];

/// Seeds a newly created vault with the predefined folder and linked Markdown note schema.
/// Existing files are never overwritten. Returns the number of files written.
pub fn seed_starter_vault(vault_root: &Path) -> Result<usize, String> {
    let mut created = 0usize;
    for (rel_path, contents) in STARTER_FILES {
        let abs = vault_root.join(rel_path);
        if abs.exists() {
            continue;
        }
        if let Some(parent) = abs.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                format!("failed to create starter folder {}: {e}", parent.display())
            })?;
        }
        std::fs::write(&abs, contents)
            .map_err(|e| format!("failed to write starter note {rel_path}: {e}"))?;
        created += 1;
    }
    Ok(created)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeds_starter_schema_without_overwriting_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        let welcome = dir.path().join("Welcome.md");
        std::fs::write(&welcome, "custom content").unwrap();

        let created = seed_starter_vault(dir.path()).unwrap();
        assert_eq!(created, STARTER_FILES.len() - 1);
        assert_eq!(std::fs::read_to_string(&welcome).unwrap(), "custom content");
        assert!(dir.path().join("Concepts/The graph view.md").exists());
        assert!(dir.path().join("Examples/Website launch.md").exists());
        assert!(dir
            .path()
            .join("Getting Started/How 2nd Brain works.md")
            .exists());
    }
}
