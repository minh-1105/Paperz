import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  importArxiv,
  importPdf,
  listPapers,
  paperOverview,
  cancelTranslation,
  sectionView,
  translateSection,
  type TranslateOptions,
} from "./api/commands";
import { AddPaper, pickPdf } from "./AddPaper";
import type { PaperOverview, SectionView, TranslationMode } from "./api/generated";
import { ContentsPanel } from "./read/ContentsPanel";
import { LibraryPanel } from "./read/LibraryPanel";
import { OverwriteBar } from "./read/OverwriteBar";
import { TranslateActions, savedMode } from "./read/TranslateActions";
import {
  applyEvent,
  finishProgress,
  startProgress,
  type TranslateProgress,
} from "./read/translate";
import { Reader, type Side } from "./Reader";
import { clampPanelWidth, clampSplit, loadShell, panelForMode, saveShell } from "./shell/layout";
import type { Layout, Mode, PanelId, ShellState } from "./shell/layout";
import { Rail, railClick } from "./shell/Rail";
import { SidePanel } from "./shell/SidePanel";
import { TopBar } from "./shell/TopBar";
import { useAsync } from "./useAsync";
import { appWindow } from "./WindowControls";
import type { TFunction } from "i18next";

const SIDE_KEY = "paperz.translationSide";
const windowActions = appWindow();

function savedSide(): Side {
  return localStorage.getItem(SIDE_KEY) === "left" ? "left" : "right";
}

const PANEL_TITLE: Record<PanelId, string> = {
  library: "shell.library",
  contents: "shell.contents",
  files: "shell.files",
};

/** A failed translation, in the user's language: missing settings come as codes. */
function translateError(error: string, t: TFunction): string {
  const [code, value = ""] = error.split(":", 2);
  if (code === "model_not_set") {
    return t("translate.modelNotSet", {
      mode: t(value === "careful" ? "translate.careful" : "translate.draft"),
      key: value,
    });
  }
  if (code === "missing_key") return t("translate.missingKey", { provider: value });
  return t("translate.stopped", { message: error });
}

export function App() {
  const { t } = useTranslation();
  const [shell, setShell] = useState<ShellState>(() => loadShell());
  const [papers, reloadPapers] = useAsync(listPapers, "papers");
  const [docId, setDocId] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  // Bumped after an import, so an open paper that was re-imported is read again.
  const [imports, setImports] = useState(0);
  const [chosenSection, setChosenSection] = useState<string | null>(null);
  const [side, setSide] = useState<Side>(savedSide);
  const [translateMode, setTranslateMode] = useState<TranslationMode>(savedMode);
  // The one translation running (or the last one, with its result) and its section.
  const [progress, setProgress] = useState<TranslateProgress | null>(null);
  // Translate again was asked for a section holding your own edits: keep or replace them?
  const [askOverwrite, setAskOverwrite] = useState<{ docId: string; sectionId: string } | null>(
    null,
  );

  useEffect(() => saveShell(shell), [shell]);

  const update = useCallback(
    (change: Partial<ShellState>) => setShell((s) => ({ ...s, ...change })),
    [],
  );
  const togglePanel = useCallback(() => setShell((s) => ({ ...s, panelOpen: !s.panelOpen })), []);

  // Ctrl/Cmd+B toggles the side panel; Escape closes Add paper. The Layout menu handles its
  // own Escape first and stops it, so one press closes only the menu.
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === "b") {
        e.preventDefault();
        togglePanel();
      } else if (e.key === "Escape") {
        if (askOverwrite !== null) setAskOverwrite(null);
        else setAdding(false);
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [togglePanel, askOverwrite]);

  const [overview, reloadOverview] = useAsync<PaperOverview | null>(
    () => (docId ? paperOverview(docId) : Promise.resolve(null)),
    `overview:${docId}:${imports}`,
  );
  const sections = overview.status === "done" ? (overview.value?.sections ?? []) : [];
  // The chosen section if it belongs to this paper, else the first one.
  const sectionId = sections.some((s) => s.id === chosenSection)
    ? chosenSection
    : (sections[0]?.id ?? null);
  const [view, reloadView] = useAsync<SectionView | null>(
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
  const translate = (options: TranslateOptions) => {
    if (!docId || !sectionId || progress?.running) return;
    const [doc, section] = [docId, sectionId];
    setAskOverwrite(null);
    setProgress(startProgress(doc, section));
    translateSection(doc, section, translateMode, options, (event) => {
      setProgress((p) => (p ? applyEvent(p, event) : p));
      if (event.event === "block_finished") {
        reloadView();
        reloadOverview();
      }
    }).then(
      () => {
        setProgress((p) => (p ? finishProgress(p) : p));
        reloadPapers();
      },
      (error: unknown) => {
        const text = String(error);
        setProgress((p) =>
          p
            ? text === "cancelled"
              ? finishProgress(p, undefined, true)
              : finishProgress(p, translateError(text, t))
            : p,
        );
        reloadPapers();
      },
    );
  };
  // Translations you wrote in the section on screen.
  const edited =
    view.status === "done" && view.value
      ? (view.value.heading_translation?.origin === "human" ? 1 : 0) +
        view.value.blocks.filter((b) => b.translation?.origin === "human").length
      : 0;
  const translateAgain = () => {
    if (!docId || !sectionId) return;
    if (edited > 0) setAskOverwrite({ docId, sectionId });
    else translate({ retranslate: true, overwriteHuman: false });
  };
  const setMode = (mode: Mode) => update({ mode, panel: panelForMode(shell.panel, mode) });

  const source = overview.status === "done" ? overview.value?.source.kind : undefined;
  const paperOverviewState =
    overview.status === "done"
      ? overview.value
        ? { status: "done" as const, value: overview.value }
        : undefined
      : overview;

  const reading = shell.mode === "read";
  const original = t("reader.original");
  const translation = t("reader.translation");
  const paneNames: [string, string] = reading
    ? side === "right"
      ? [original, translation]
      : [translation, original]
    : [t("write.editor"), t("write.pdf")];
  const title = !reading
    ? ""
    : adding
      ? t("add.title")
      : overview.status === "done" && overview.value
        ? overview.value.title
        : "";
  const pdfTag = reading && !adding && (source === "pdf_basic" || source === "pdf_full") && (
    <span className="tag" title={t("topbar.pdfHint")}>
      {t("topbar.pdf")}
    </span>
  );

  const shownProgress =
    progress && progress.docId === docId && progress.sectionId === sectionId ? progress : undefined;
  const actions = reading && (
    <TranslateActions
      mode={translateMode}
      onMode={setTranslateMode}
      onTranslate={() => translate({ retranslate: false, overwriteHuman: false })}
      onRetranslate={translateAgain}
      onStop={() => void cancelTranslation()}
      running={progress?.running === true}
      disabled={adding || !docId || !sectionId}
    />
  );

  const panelBody = () => {
    switch (shell.panel) {
      case "library":
        return (
          <LibraryPanel
            papers={papers}
            selected={docId}
            onSelect={openPaper}
            onAdd={() => setAdding(true)}
            adding={adding}
          />
        );
      case "contents":
        return (
          <ContentsPanel
            overview={docId ? paperOverviewState : undefined}
            section={sectionId}
            onSection={(id) => {
              setAdding(false);
              setChosenSection(id);
            }}
          />
        );
      case "files":
        return <p className="muted">{t("write.noProject")}</p>;
    }
  };

  return (
    <div className="app">
      <TopBar
        title={title}
        mode={shell.mode}
        onMode={setMode}
        panelOpen={shell.panelOpen}
        onTogglePanel={togglePanel}
        layout={shell.layout}
        onLayout={(layout: Layout) => update({ layout })}
        paneNames={paneNames}
        onSwap={reading ? swap : undefined}
        tag={pdfTag}
        actions={actions}
        windowActions={windowActions}
      />
      <div className="workspace">
        <Rail
          mode={shell.mode}
          panel={shell.panel}
          panelOpen={shell.panelOpen}
          onPanel={(id) => update(railClick(shell, id))}
        />
        {shell.panelOpen && (
          <SidePanel
            title={t(PANEL_TITLE[shell.panel])}
            width={shell.panelWidth}
            onWidth={(px) => update({ panelWidth: clampPanelWidth(px) })}
          >
            {panelBody()}
          </SidePanel>
        )}
        <main className="reader">
          {!reading && <p className="muted center">{t("write.noProject")}</p>}
          {reading && adding && (
            <AddPaper
              importers={{ arxiv: importArxiv, pdf: importPdf, pickPdf }}
              onImported={imported}
              onOpen={openPaper}
            />
          )}
          {reading && !adding && docId === null && (
            <p className="muted center">{t("main.pickPaper")}</p>
          )}
          {reading &&
            !adding &&
            askOverwrite &&
            askOverwrite.docId === docId &&
            askOverwrite.sectionId === sectionId && (
              <OverwriteBar
                edited={edited}
                onKeep={() => translate({ retranslate: true, overwriteHuman: false })}
                onReplace={() => translate({ retranslate: true, overwriteHuman: true })}
                onCancel={() => setAskOverwrite(null)}
              />
            )}
          {reading && !adding && shownProgress?.error && (
            <p className="notice" role="alert">
              {shownProgress.error}
            </p>
          )}
          {reading && !adding && view.status === "failed" && (
            <p className="muted center">{view.message}</p>
          )}
          {reading && !adding && view.status === "done" && view.value && (
            <Reader
              key={view.value.section_id}
              view={view.value}
              summary={sections.find((s) => s.id === sectionId)}
              translationSide={side}
              layout={shell.layout}
              split={shell.split.read}
              onSplit={(pct) => update({ split: { ...shell.split, read: clampSplit(pct) } })}
              onSwap={swap}
              progress={shownProgress}
            />
          )}
        </main>
      </div>
    </div>
  );
}
