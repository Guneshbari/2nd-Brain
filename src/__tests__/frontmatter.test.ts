import { describe, expect, it } from "vitest";
import {
  parseFrontmatter,
  removeFrontmatterProperty,
  removeFrontmatterTag,
  upsertFrontmatterProperty,
  upsertFrontmatterTag,
} from "../lib/frontmatter";

describe("YAML frontmatter helpers", () => {
  it("adds and removes tags without duplicating existing tags", () => {
    let doc = "# Hello\nBody";
    doc = upsertFrontmatterTag(doc, "#research, ideas");
    expect(doc).toContain("tags: [research, ideas]");
    expect(doc).toContain("# Hello\nBody");

    doc = upsertFrontmatterTag(doc, "ideas, notes");
    expect(parseFrontmatter(doc).tags).toEqual(["research", "ideas", "notes"]);

    doc = removeFrontmatterTag(doc, "ideas");
    expect(parseFrontmatter(doc).tags).toEqual(["research", "notes"]);
  });

  it("upserts and removes custom properties and date", () => {
    let doc = "Note content";
    doc = upsertFrontmatterProperty(doc, "status", "draft");
    doc = upsertFrontmatterProperty(doc, "date", "2026-12-29");
    const parsed = parseFrontmatter(doc);
    expect(parsed.date).toBe("2026-12-29");
    expect(parsed.properties).toEqual([{ key: "status", value: "draft" }]);

    doc = upsertFrontmatterProperty(doc, "status", "done");
    expect(parseFrontmatter(doc).properties).toEqual([{ key: "status", value: "done" }]);

    doc = removeFrontmatterProperty(doc, "status");
    expect(parseFrontmatter(doc).properties).toEqual([]);
  });

  it("parses multi-line YAML tag lists cleanly", () => {
    const doc = "---\ntags:\n  - alpha\n  - beta\ndate: 2026-12-01\n---\nHello";
    const parsed = parseFrontmatter(doc);
    expect(parsed.tags).toEqual(["alpha", "beta"]);
    expect(parsed.date).toBe("2026-12-01");
  });
});
