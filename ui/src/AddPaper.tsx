import { open } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import type { ImportSummary, PageProgress } from "./api/generated";
import { Spinner } from "./components/ui/spinner-clean";
import { Meter } from "./shell/ProgressMark";

export interface Importers {
  arxiv: (id: string, onPages: (p: PageProgress) => void) => Promise<ImportSummary>;
  /** A DOI or PMCID: PubMed Central, or arXiv when the paper is there. */
  doi: (id: string, onPages: (p: PageProgress) => void) => Promise<ImportSummary>;
  pdf: (path: string, onPages: (p: PageProgress) => void) => Promise<ImportSummary>;
  /** Asks the user for a PDF file; `null` if they cancel. */
  pickPdf: () => Promise<string | null>;
}

export async function pickPdf(): Promise<string | null> {
  const path = await open({ multiple: false, directory: false, filters: [{ name: "PDF", extensions: ["pdf"] }] });
  return typeof path === "string" ? path : null;
}

/** Whether `input` names a paper by DOI or PubMed Central ID rather than by arXiv ID. */
export function isDoiOrPmcid(input: string): boolean {
  const s = input.trim().toLowerCase();
  return (
    /^(doi:\s*)?10\.\d{4,}/.test(s) ||
    /^pmc\d+$/.test(s) ||
    /(^|[/.])doi\.org\//.test(s) ||
    /(ncbi\.nlm\.nih\.gov|europepmc\.org)\//.test(s)
  );
}

type Status =
  | { state: "idle" }
  | { state: "running"; pages: PageProgress | null }
  | { state: "done"; summary: ImportSummary }
  | { state: "failed"; message: string };

interface Props {
  importers: Importers;
  /** Called after a successful import, so the library list can refresh. */
  onImported: (summary: ImportSummary) => void;
  onOpen: (docId: string) => void;
}

export function AddPaper({ importers, onImported, onOpen }: Props) {
  const { t } = useTranslation();
  const [id, setId] = useState("");
  const [status, setStatus] = useState<Status>({ state: "idle" });
  const running = status.state === "running";

  const run = async (work: (onPages: (p: PageProgress) => void) => Promise<ImportSummary>) => {
    setStatus({ state: "running", pages: null });
    try {
      const summary = await work((pages) => setStatus({ state: "running", pages }));
      setStatus({ state: "done", summary });
      onImported(summary);
    } catch (error) {
      setStatus({ state: "failed", message: errorText(String(error), t) });
    }
  };

  const fromId = () => {
    const input = id.trim();
    if (input === "") return;
    const importer = isDoiOrPmcid(input) ? importers.doi : importers.arxiv;
    void run((onPages) => importer(input, onPages));
  };
  const fromPdf = async () => {
    const path = await importers.pickPdf();
    if (path) void run((onPages) => importers.pdf(path, onPages));
  };

  return (
    <div className="panel">
      <h1>{t("add.title")}</h1>
      <section>
        <label className="field-label" htmlFor="arxiv-id">
          {t("add.arxivLabel")}
        </label>
        <div className="field-row">
          <input
            id="arxiv-id"
            className="input"
            placeholder="1706.03762"
            value={id}
            disabled={running}
            onChange={(e) => setId(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && fromId()}
          />
          <button type="button" className="btn solid" disabled={running || id.trim() === ""} onClick={fromId}>
            {t("add.import")}
          </button>
        </div>
        <p className="hint">{t("add.arxivHint")}</p>
      </section>
      <section>
        <div className="field-label">{t("add.pdfLabel")}</div>
        <button type="button" className="btn" disabled={running} onClick={() => void fromPdf()}>
          {t("add.pickPdf")}
        </button>
      </section>
      <div className="status" aria-live="polite">
        {status.state === "running" && (
          <>
            <p className="working">
              <Spinner />
              <span>
                {status.pages
                  ? t("add.pages", { done: status.pages.done, total: status.pages.total })
                  : t("add.running")}
              </span>
            </p>
            {status.pages && <Meter done={status.pages.done} total={status.pages.total} />}
          </>
        )}
        {status.state === "failed" && <p className="error">{status.message}</p>}
        {status.state === "done" && <Result summary={status.summary} onOpen={onOpen} />}
      </div>
    </div>
  );
}

function Result({ summary, onOpen }: { summary: ImportSummary; onOpen: (docId: string) => void }) {
  const { t } = useTranslation();
  return (
    <div className="result">
      <p>
        <strong>{t("add.added", { title: summary.title })}</strong>
      </p>
      <ul>
        <li>{t("add.sections", { count: summary.sections })}</li>
        {summary.from_pdf && <li>{t("add.fromPdf")}</li>}
        {summary.moved > 0 && <li>{t("add.moved", { count: summary.moved })}</li>}
        {summary.outdated > 0 && <li>{t("add.outdated", { count: summary.outdated })}</li>}
      </ul>
      {summary.warnings.length > 0 && (
        <details>
          <summary>{t("add.warnings", { count: summary.warnings.length })}</summary>
          <ul>
            {summary.warnings.map((w, i) => (
              <li key={i}>{w}</li>
            ))}
          </ul>
        </details>
      )}
      <button type="button" className="btn solid" onClick={() => onOpen(summary.doc_id)}>
        {t("add.open")}
      </button>
    </div>
  );
}

/** The app's error codes have their own text; other errors are shown as they come. */
function errorText(error: string, t: TFunction): string {
  const noFullText = "no_full_text:";
  if (error.startsWith(noFullText)) {
    const url = error.slice(noFullText.length);
    return url === "" ? t("add.noFullText") : `${t("add.noFullText")} ${t("add.openCopy", { url })}`;
  }
  const unavailable = "service_unavailable:";
  if (error.startsWith(unavailable)) {
    return t("add.serviceUnavailable", { service: error.slice(unavailable.length) });
  }
  switch (error) {
    case "pdf_parser_missing":
      return t("add.noPdfParser");
    case "empty_id":
      return t("add.emptyId");
    case "invalid_doi":
      return t("add.invalidDoi");
    case "doi_not_found":
      return t("add.doiNotFound");
    default:
      return t("add.failed", { message: error });
  }
}
