import { useEffect, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { SearchHit, SearchResults } from "../api/generated";

/** Wait after the last key before searching. */
export const SEARCH_DELAY_MS = 250;

/** A snippet for display: whole `⟦…⟧` placeholder tokens become `⋯`; a token cut by the
 *  snippet's start or end is removed, so no broken bracket shows. */
export function cleanSnippet(snippet: string): string {
  let text = snippet.replace(/⟦\/?F\d+⟧/g, "").replace(/⟦[^⟦⟧]*⟧/g, "⋯");
  const close = text.indexOf("⟧");
  if (close !== -1 && !text.slice(0, close).includes("⟦")) text = text.slice(close + 1);
  return text.replace(/⟦[^⟧]*$/, "");
}

/** `text` with every occurrence of the query's words in `<mark>`, ignoring case. */
function marked(text: string, query: string): ReactNode[] {
  const words = query.toLocaleLowerCase().split(/\s+/).filter(Boolean);
  if (words.length === 0) return [text];
  const lower = text.toLocaleLowerCase();
  // Lowercasing keeps lengths for the letters a paper uses (Vietnamese included).
  if (lower.length !== text.length) return [text];
  const hits: boolean[] = new Array<boolean>(text.length).fill(false);
  for (const word of words) {
    for (let at = lower.indexOf(word); at !== -1; at = lower.indexOf(word, at + 1)) {
      hits.fill(true, at, at + word.length);
    }
  }
  const out: ReactNode[] = [];
  let start = 0;
  for (let i = 1; i <= text.length; i++) {
    if (i === text.length || hits[i] !== hits[start]) {
      const piece = text.slice(start, i);
      out.push(hits[start] ? <mark key={start}>{piece}</mark> : piece);
      start = i;
    }
  }
  return out;
}

export type Found =
  | { query: string; results: SearchResults }
  | { query: string; error: string };

/** What the panel shows, kept by its owner while the panel is closed. */
export interface SearchMemory {
  query: string;
  found: Found | null;
}

interface Props {
  search: (query: string) => Promise<SearchResults>;
  onOpen: (hit: SearchHit) => void;
  /** Where to start from: the query and hits shown when the panel last closed (read once). */
  memory?: () => SearchMemory;
  /** Told whenever the query or the hits change. */
  onMemory?: (memory: SearchMemory) => void;
}

/** Search the library's titles, original texts and translations. Inside a `SidePanel`. */
export function SearchPanel({ search, onOpen, memory, onMemory }: Props) {
  const { t } = useTranslation();
  const [query, setQuery] = useState(() => memory?.().query ?? "");
  const [found, setFound] = useState<Found | null>(() => memory?.().found ?? null);
  useEffect(() => onMemory?.({ query, found }), [query, found, onMemory]);
  // Only the answer to the latest query is shown.
  const latest = useRef(0);
  const trimmed = query.trim();

  useEffect(() => {
    const ask = ++latest.current;
    if (!trimmed) return;
    const timer = setTimeout(() => {
      search(trimmed).then(
        (results) => ask === latest.current && setFound({ query: trimmed, results }),
        (error: unknown) =>
          ask === latest.current && setFound({ query: trimmed, error: String(error) }),
      );
    }, SEARCH_DELAY_MS);
    return () => clearTimeout(timer);
  }, [trimmed, search]);

  const shown = trimmed && found ? found : null;
  return (
    <>
      <input
        className="search"
        type="search"
        aria-label={t("search.label")}
        placeholder={t("search.placeholder")}
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        autoFocus
      />
      {shown && "error" in shown && (
        <p className="muted">{t("search.failed", { message: shown.error })}</p>
      )}
      {shown && "results" in shown && (
        <>
          <div className="sub-label" role="status">
            {shown.results.total === 0
              ? t("search.none")
              : shown.results.total > shown.results.hits.length
                ? t("search.shown", {
                    count: shown.results.total,
                    shown: shown.results.hits.length,
                  })
                : t("search.results", { count: shown.results.total })}
          </div>
          {shown.results.hits.map((hit) => (
            <button
              key={`${hit.doc_id}/${hit.block_id ?? ""}`}
              type="button"
              className="hit"
              onClick={() => onOpen(hit)}
            >
              <span className="p">
                {hit.section_heading ? `${hit.title} · ${cleanSnippet(hit.section_heading)}` : hit.title}
              </span>
              <span className="s">{marked(cleanSnippet(hit.snippet), shown.query)}</span>
            </button>
          ))}
        </>
      )}
    </>
  );
}
