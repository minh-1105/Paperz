import { useState } from "react";
import { useTranslation } from "react-i18next";
import { importArxiv, importPdf, listPapers, paperOverview, sectionView } from "./api/commands";
import { AddPaper, pickPdf } from "./AddPaper";
import type { PaperOverview, SectionView } from "./api/generated";
import { Reader, type Side } from "./Reader";
import { Sidebar } from "./Sidebar";
import { useAsync } from "./useAsync";
import { WindowControls, appWindow } from "./WindowControls";
import { Brand } from "./Brand";

const SIDE_KEY = "paperz.translationSide";
const windowActions = appWindow();

function savedSide(): Side {
  return localStorage.getItem(SIDE_KEY) === "left" ? "left" : "right";
}

export function App() {
  const { t } = useTranslation();
  const [papers, reloadPapers] = useAsync(listPapers, "papers");
  const [docId, setDocId] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  // Bumped after an import, so an open paper that was re-imported is read again.
  const [imports, setImports] = useState(0);
  const [chosenSection, setChosenSection] = useState<string | null>(null);
  const [side, setSide] = useState<Side>(savedSide);

  const [overview] = useAsync<PaperOverview | null>(
    () => (docId ? paperOverview(docId) : Promise.resolve(null)),
    `overview:${docId}:${imports}`,
  );
  const sections = overview.status === "done" ? (overview.value?.sections ?? []) : [];
  // The chosen section if it belongs to this paper, else the first one.
  const sectionId = sections.some((s) => s.id === chosenSection)
    ? chosenSection
    : (sections[0]?.id ?? null);
  const [view] = useAsync<SectionView | null>(
    () => (docId && sectionId ? sectionView(docId, sectionId) : Promise.resolve(null)),
    `section:${docId}:${sectionId}:${imports}`,
  );

  const swap = () => {
    const next: Side = side === "right" ? "left" : "right";
    localStorage.setItem(SIDE_KEY, next);
    setSide(next);
  };
  const openPaper = (id: string) => {
    setAdding(false);
    setDocId(id);
    setChosenSection(null);
  };
  const imported = () => {
    reloadPapers();
    setImports((n) => n + 1);
  };
  const source = overview.status === "done" ? overview.value?.source.kind : undefined;
  const paperOverviewState =
    overview.status === "done"
      ? overview.value
        ? { status: "done" as const, value: overview.value }
        : undefined
      : overview;

  return (
    <div className="app">
      {/* The window has no title bar: this bar moves it (drag) and zooms it (double-click). */}
      <header className="topbar" data-tauri-drag-region>
        <Brand />
        <span className="topbar-title" data-tauri-drag-region>
          {adding
            ? t("add.title")
            : overview.status === "done" && overview.value
              ? overview.value.title
              : ""}
        </span>
        {!adding && (source === "pdf_basic" || source === "pdf_full") && (
          <span className="tag" title={t("topbar.pdfHint")}>
            {t("topbar.pdf")}
          </span>
        )}
        {docId && !adding && (
          <button type="button" className="btn" onClick={swap} title={t("topbar.swapHint")}>
            ⇄ {t("topbar.swap")}
          </button>
        )}
        <WindowControls actions={windowActions} />
      </header>
      <div className="workspace">
        <Sidebar
          papers={papers}
          selected={docId}
          onSelect={openPaper}
          overview={docId ? paperOverviewState : undefined}
          section={sectionId}
          onSection={(id) => {
            setAdding(false);
            setChosenSection(id);
          }}
          onAdd={() => setAdding(true)}
          adding={adding}
        />
        <main className="reader">
          {adding && (
            <AddPaper
              importers={{ arxiv: importArxiv, pdf: importPdf, pickPdf }}
              onImported={imported}
              onOpen={openPaper}
            />
          )}
          {!adding && docId === null && <p className="muted center">{t("main.pickPaper")}</p>}
          {!adding && view.status === "failed" && <p className="muted center">{view.message}</p>}
          {!adding && view.status === "done" && view.value && (
            <Reader
              key={view.value.section_id}
              view={view.value}
              summary={sections.find((s) => s.id === sectionId)}
              translationSide={side}
              layout="both"
              split={50}
              onSplit={() => {}}
              onSwap={swap}
            />
          )}
        </main>
      </div>
    </div>
  );
}
