import { useState } from "react";
import { useTranslation } from "react-i18next";
import { listPapers } from "./api/commands";
import { Sidebar } from "./Sidebar";
import { useAsync } from "./useAsync";

export function App() {
  const { t } = useTranslation();
  const [papers] = useAsync(listPapers, "papers");
  const [selected, setSelected] = useState<string | null>(null);
  const title =
    papers.status === "done"
      ? papers.value.find((p) => p.doc_id === selected)?.title
      : undefined;

  return (
    <div className="app">
      <header className="topbar">
        <span className="topbar-title">{title ?? "PaperZ"}</span>
      </header>
      <div className="workspace">
        <Sidebar papers={papers} selected={selected} onSelect={setSelected} />
        <main className="reader">
          {selected === null && <p className="muted center">{t("main.pickPaper")}</p>}
        </main>
      </div>
    </div>
  );
}
