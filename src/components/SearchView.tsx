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
    <div className="sb-page">
      <div className="sb-page-header">
        <div>
          <h2 className="sb-page-title">Search</h2>
          <p className="sb-page-subtitle">Full-text search across notes and extracted attachments.</p>
        </div>
      </div>

      <form onSubmit={handleSubmit} className="sb-search-bar">
        <div className="sb-search-input-wrap">
          <Search size={15} className="sb-search-input-icon" />
          <input
            type="text"
            className="sb-input"
            value={input}
            onChange={(e) => setInput(e.target.value)}
            placeholder="Search notes and files..."
            style={{ paddingLeft: 36, height: 38 }}
            autoFocus
          />
        </div>
        <button type="submit" className="sb-btn sb-btn-primary" style={{ height: 38, padding: "0 18px" }}>
          Search
        </button>
      </form>

      {searchResults.length > 0 && (
        <div className="sb-section-label" style={{ marginBottom: 8 }}>
          {searchResults.length} result{searchResults.length === 1 ? "" : "s"}
        </div>
      )}

      <div className="sb-search-list">
        {searchResults.map((r) => (
          <button
            type="button"
            key={r.id || r.path}
            className="sb-search-row"
            onClick={() => void selectFile({ id: r.id, path: r.path })}
          >
            <div className="sb-search-row-title">{r.title || r.path}</div>
            <div className="sb-search-row-path">{r.path}</div>
            {r.snip && <div className="sb-search-row-snip">{r.snip}</div>}
          </button>
        ))}
      </div>

      {searchQuery && searchResults.length === 0 && (
        <div className="sb-empty-state" style={{ minHeight: 200 }}>
          <div style={{ fontSize: 14, color: "var(--sb-text-dim)" }}>
            No matching notes found for &ldquo;{searchQuery}&rdquo;.
          </div>
          <div style={{ fontSize: 12.5 }}>Try a broader keyword or check another folder.</div>
        </div>
      )}

      {!searchQuery && searchResults.length === 0 && (
        <div className="sb-empty-state" style={{ minHeight: 200 }}>
          <div className="sb-empty-icon">
            <Search size={18} />
          </div>
          <div style={{ fontSize: 13.5 }}>Type a query above to search your local vault index.</div>
        </div>
      )}
    </div>
  );
};
