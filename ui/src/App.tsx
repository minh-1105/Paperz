import { useState } from "react";
import { useTranslation } from "react-i18next";
import { listPapers, paperOverview, sectionView } from "./api/commands";
import type { PaperOverview, SectionView } from "./api/generated";
import { Reader, type Side } from "./Reader";
import { Sidebar } from "./Sidebar";
import { useAsync } from "./useAsync";

const SIDE_KEY = "paperz.translationSide";

function savedSide(): Side {
  return localStorage.getItem(SIDE_KEY) === "left" ? "left" : "right";
}

export function App() {
  const { t } = useTranslation();
  const [papers] = useAsync(listPapers, "papers");
  const [docId, setDocId] = useState<string | null>(null);
  const [chosenSection, setChosenSection] = useState<string | null>(null);
  const [side, setSide] = useState<Side>(savedSide);

  const [overview] = useAsync<PaperOverview | null>(
    () => (docId ? paperOverview(docId) : Promise.resolve(null)),
    `overview:${docId}`,
  );
  const sections = overview.status === "done" ? (overview.value?.sections ?? []) : [];
  // The chosen section if it belongs to this paper, else the first one.
  const sectionId = sections.some((s) => s.id === chosenSection)
    ? chosenSection
    : (sections[0]?.id ?? null);
  const [view] = useAsync<SectionView | null>(
    () => (docId && sectionId ? sectionView(docId, sectionId) : Promise.resolve(null)),
    `section:${docId}:${sectionId}`,
  );

  const swap = () => {
    const next: Side = side === "right" ? "left" : "right";
    localStorage.setItem(SIDE_KEY, next);
    setSide(next);
  };
  const openPaper = (id: string) => {
    setDocId(id);
    setChosenSection(null);
  };
  const paperOverviewState =
    overview.status === "done"
      ? overview.value
        ? { status: "done" as const, value: overview.value }
        : undefined
      : overview;

  return (
    <div className="app">
      <header className="topbar">
        <span className="topbar-title">
          {overview.status === "done" && overview.value ? overview.value.title : "PaperZ"}
        </span>
        {docId && (
          <button type="button" className="btn" onClick={swap} title={t("topbar.swapHint")}>
            ⇄ {t("topbar.swap")}
          </button>
        )}
      </header>
      <div className="workspace">
        <Sidebar
          papers={papers}
          selected={docId}
          onSelect={openPaper}
          overview={docId ? paperOverviewState : undefined}
          section={sectionId}
          onSection={setChosenSection}
        />
        <main className="reader">
          {docId === null && <p className="muted center">{t("main.pickPaper")}</p>}
          {view.status === "failed" && <p className="muted center">{view.message}</p>}
          {view.status === "done" && view.value && (
            <Reader
              key={view.value.section_id}
              view={view.value}
              summary={sections.find((s) => s.id === sectionId)}
              translationSide={side}
            />
          )}
        </main>
      </div>
    </div>
  );
}
