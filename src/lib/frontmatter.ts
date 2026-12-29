export interface NoteProperty {
  key: string;
  value: string;
}

export interface ParsedFrontmatter {
  hasFrontmatter: boolean;
  start: number;
  end: number;
  tags: string[];
  date: string | null;
  properties: NoteProperty[];
}

export function todayIsoDate(): string {
  const now = new Date();
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, "0");
  const d = String(now.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

function splitFrontmatter(doc: string): {
  hasFrontmatter: boolean;
  end: number;
  body: string;
  lines: string[];
  rest: string;
} {
  const match = /^---[ \t]*\r?\n([\s\S]*?)\r?\n---[ \t]*(?:\r?\n|$)/.exec(doc);
  if (!match) {
    return {
      hasFrontmatter: false,
      end: 0,
      body: "",
      lines: [],
      rest: doc,
    };
  }
  const body = match[1];
  return {
    hasFrontmatter: true,
    end: match[0].length,
    body,
    lines: body.split(/\r?\n/),
    rest: doc.slice(match[0].length),
  };
}

function serializeFrontmatter(lines: string[], rest: string): string {
  const cleaned = lines.filter((l, i, arr) => {
    if (l.trim().length > 0) return true;
    return i > 0 && i < arr.length - 1;
  });
  if (cleaned.length === 0) return rest;
  return `---\n${cleaned.join("\n")}\n---\n${rest}`;
}

function normalizeTag(raw: string): string {
  return raw.trim().replace(/^#+/, "").replace(/\s+/g, "-");
}

function stripQuotes(val: string): string {
  const t = val.trim();
  if ((t.startsWith('"') && t.endsWith('"')) || (t.startsWith("'") && t.endsWith("'"))) {
    return t.slice(1, -1);
  }
  return t;
}

export function parseFrontmatter(doc: string): ParsedFrontmatter {
  const { hasFrontmatter, end, lines } = splitFrontmatter(doc);
  if (!hasFrontmatter) {
    return { hasFrontmatter: false, start: 0, end: 0, tags: [], date: null, properties: [] };
  }

  const tags: string[] = [];
  let date: string | null = null;
  const properties: NoteProperty[] = [];

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    const kv = /^([A-Za-z_][A-Za-z0-9_-]*):[ \t]*(.*)$/.exec(line);
    if (!kv) continue;
    const key = kv[1];
    const rawVal = kv[2].trim();

    if (key.toLowerCase() === "tags") {
      if (rawVal.startsWith("[") && rawVal.endsWith("]")) {
        rawVal
          .slice(1, -1)
          .split(",")
          .map((t) => normalizeTag(stripQuotes(t)))
          .filter(Boolean)
          .forEach((t) => {
            if (!tags.includes(t)) tags.push(t);
          });
      } else if (rawVal.length > 0) {
        rawVal
          .split(/[,\s]+/)
          .map((t) => normalizeTag(stripQuotes(t)))
          .filter(Boolean)
          .forEach((t) => {
            if (!tags.includes(t)) tags.push(t);
          });
      } else {
        let j = i + 1;
        while (j < lines.length && /^[ \t]+-[ \t]+(.+)$/.test(lines[j])) {
          const item = lines[j].replace(/^[ \t]+-[ \t]+/, "");
          const norm = normalizeTag(stripQuotes(item));
          if (norm && !tags.includes(norm)) tags.push(norm);
          j++;
        }
      }
      continue;
    }

    if (key.toLowerCase() === "date") {
      date = stripQuotes(rawVal) || null;
      continue;
    }

    properties.push({ key, value: stripQuotes(rawVal) });
  }

  return { hasFrontmatter: true, start: 0, end, tags, date, properties };
}

function writeTagsToLines(lines: string[], tags: string[]): string[] {
  const next: string[] = [];
  let replaced = false;

  for (let i = 0; i < lines.length; i++) {
    if (/^tags:[ \t]*/i.test(lines[i])) {
      if (tags.length > 0) {
        next.push(`tags: [${tags.join(", ")}]`);
      }
      replaced = true;
      // Skip following YAML list items belonging to tags:
      while (i + 1 < lines.length && /^[ \t]+-[ \t]+/.test(lines[i + 1])) {
        i++;
      }
      continue;
    }
    next.push(lines[i]);
  }

  if (!replaced && tags.length > 0) {
    next.unshift(`tags: [${tags.join(", ")}]`);
  }
  return next;
}

export function upsertFrontmatterTag(doc: string, rawTags: string): string {
  const parsed = parseFrontmatter(doc);
  const incoming = rawTags
    .split(/[\n,]+/)
    .map(normalizeTag)
    .filter(Boolean);
  if (incoming.length === 0) return doc;
  const merged = [...parsed.tags];
  for (const tag of incoming) {
    if (!merged.includes(tag)) merged.push(tag);
  }
  const { lines, rest } = splitFrontmatter(doc);
  return serializeFrontmatter(writeTagsToLines(lines, merged), rest);
}

export function removeFrontmatterTag(doc: string, tag: string): string {
  const parsed = parseFrontmatter(doc);
  const target = normalizeTag(tag);
  const nextTags = parsed.tags.filter((t) => t !== target);
  const { lines, rest } = splitFrontmatter(doc);
  return serializeFrontmatter(writeTagsToLines(lines, nextTags), rest);
}

export function upsertFrontmatterProperty(doc: string, rawKey: string, rawValue: string): string {
  const key = rawKey.trim().replace(/[^A-Za-z0-9_-]/g, "");
  if (!key) return doc;
  const value = rawValue.trim();
  const { lines, rest } = splitFrontmatter(doc);
  const out: string[] = [];
  let updated = false;
  for (const line of lines) {
    if (new RegExp(`^${key}:[ \\t]*`, "i").test(line)) {
      out.push(`${key}: ${value}`);
      updated = true;
    } else {
      out.push(line);
    }
  }
  if (!updated) {
    out.push(`${key}: ${value}`);
  }
  return serializeFrontmatter(out, rest);
}

export function removeFrontmatterProperty(doc: string, key: string): string {
  const { lines, rest } = splitFrontmatter(doc);
  const out = lines.filter((line) => !new RegExp(`^${key}:[ \\t]*`, "i").test(line));
  return serializeFrontmatter(out, rest);
}
