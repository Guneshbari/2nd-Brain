import React, { useState } from "react";
import { Search } from "lucide-react";
import { useAppState } from "../state/appStore";

export const SearchView: React.FC = () => {
  const { searchQuery, searchResults, runSearch, selectFile } = useAppState();
  const [input, setInput] = useState(searchQuery);

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    runSearch(input);
  };

  return (
    <div style={{ padding: 20 }}>
      <form onSubmit={handleSubmit} style={{ display: "flex", gap: 8, marginBottom: 16 }}>
        <input
          type="text"
          value={input}
          onChange={(e) => setInput(e.target.value)}
          placeholder="Search notes and files (FTS5)..."
          style={{ flex: 1, padding: "8px 12px" }}
        />
        <button type="submit" className="btn-primary" style={{ display: "flex", alignItems: "center", gap: 6 }}>
          <Search size={14} /> Search
        </button>
      </form>
      <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
        {searchResults.map((r) => (
          <div
            key={r.id || r.path}
            onClick={() => selectFile({ id: r.id, path: r.path })}
            style={{ padding: 12, border: "1px solid var(--benai-line, #ddd)", borderRadius: 6, cursor: "pointer" }}
          >
            <div style={{ fontWeight: 600 }}>{r.title || r.path}</div>
            <div style={{ fontSize: 12, opacity: 0.7 }}>{r.path}</div>
            {r.snip && <div style={{ fontSize: 13, marginTop: 4 }}>{r.snip}</div>}
          </div>
        ))}
        {searchQuery && searchResults.length === 0 && (
          <div style={{ opacity: 0.65 }}>No matching notes found for &ldquo;{searchQuery}&rdquo;.</div>
        )}
      </div>
    </div>
  );
};
