import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import type { StoredTerm } from "../api/generated";
import { needsSettings, settingsMessage } from "../settingsErrors";
import { Icon } from "../shell/icons";
import type { Glossary } from "./useGlossary";

interface Props {
  glossary: Glossary;
  /** The paper and section on screen, in read mode; terms can be proposed for it. */
  at: { docId: string; sectionId: string } | null;
  onOpenSettings: () => void;
}

const ORDER: Record<StoredTerm["status"], number> = { pending: 0, approved: 1, rejected: 2 };

/** Pending terms first, then approved, then rejected; by source term within each. */
export function sortTerms(terms: StoredTerm[]): StoredTerm[] {
  return [...terms].sort(
    (a, b) =>
      ORDER[a.status] - ORDER[b.status] ||
      a.source_term.localeCompare(b.source_term, undefined, { sensitivity: "base" }),
  );
}

/** A glossary error in the user's language: codes come from the commands. */
function termError(error: string, t: TFunction): string {
  if (error === "already_approved") return t("glossary.alreadyApproved");
  if (error === "invalid_term") return t("glossary.invalid");
  return t("glossary.failed", { message: error });
}

/** Who proposed a term, for its meta line; nothing for the user's own terms. */
function proposer(term: StoredTerm, t: TFunction): string | null {
  if (term.proposed_by === "agent:terminology") return t("glossary.byAgent");
  if (term.proposed_by.startsWith("mcp:")) {
    return t("glossary.byClient", { name: term.proposed_by.slice(4) || "MCP" });
  }
  return null;
}

/** The glossary: approve or reject pending terms, add your own, delete, and ask the
 *  Terminology agent to propose terms for the section on screen. Inside a `SidePanel`. */
export function GlossaryPanel({ glossary, at, onOpenSettings }: Props) {
  const { t } = useTranslation();
  const [source, setSource] = useState("");
  const [target, setTarget] = useState("");
  const [keep, setKeep] = useState(false);
  const { terms, errors, proposal } = glossary;
  const ready = source.trim() !== "" && (keep || target.trim() !== "");

  const add = (e: React.FormEvent) => {
    e.preventDefault();
    if (!ready) return;
    void glossary
      .add({
        source_term: source.trim(),
        target_term: keep ? null : target.trim(),
        keep_english: keep,
        note: null,
      })
      .then((stored) => {
        if (!stored) return;
        setSource("");
        setTarget("");
        setKeep(false);
      });
  };

  const here =
    proposal && at && proposal.docId === at.docId && proposal.sectionId === at.sectionId
      ? proposal
      : null;
  const busy = proposal !== null && "running" in proposal;

  return (
    <>
      <form className="term-form" onSubmit={add}>
        <input
          aria-label={t("glossary.source")}
          placeholder={t("glossary.source")}
          value={source}
          onChange={(e) => setSource(e.target.value)}
        />
        <input
          aria-label={t("glossary.target")}
          placeholder={t("glossary.target")}
          value={keep ? "" : target}
          disabled={keep}
          onChange={(e) => setTarget(e.target.value)}
        />
        <div className="term-form-row">
          <label>
            <input type="checkbox" checked={keep} onChange={(e) => setKeep(e.target.checked)} />
            {t("glossary.keepEnglish")}
          </label>
          <button type="submit" className="mini solid" disabled={!ready}>
            <Icon name="plus" size={12} />
            {t("glossary.add")}
          </button>
        </div>
        {glossary.addError !== null && (
          <p className="term-error">{termError(glossary.addError, t)}</p>
        )}
      </form>

      {terms.status === "failed" && (
        <p className="muted">{t("glossary.loadFailed", { message: terms.message })}</p>
      )}
      {terms.status === "done" && terms.value.length === 0 && (
        <p className="muted">{t("glossary.empty")}</p>
      )}
      {terms.status === "done" &&
        sortTerms(terms.value).map((term) => {
          const by = proposer(term, t);
          return (
            <div key={term.id} className={`term-item ${term.status}`} data-term={term.id}>
              <div>
                <span className="t">{term.source_term}</span>
                {" → "}
                <span className="v">
                  {term.keep_english ? t("glossary.kept") : (term.target_term ?? "")}
                </span>
              </div>
              {term.note && <div className="ctx">{term.note}</div>}
              {by && <div className="ctx">{by}</div>}
              {term.status === "pending" ? (
                <div className="acts">
                  <button
                    type="button"
                    className="mini solid"
                    onClick={() => glossary.approve(term.id)}
                  >
                    <Icon name="check" size={12} />
                    {t("glossary.approve")}
                  </button>
                  <button type="button" className="mini" onClick={() => glossary.reject(term.id)}>
                    <Icon name="x" size={12} />
                    {t("glossary.reject")}
                  </button>
                </div>
              ) : (
                <div className="acts">
                  <span className="ctx">
                    {t(term.status === "approved" ? "glossary.approved" : "glossary.rejected")}
                  </span>
                  <button type="button" className="mini" onClick={() => glossary.remove(term.id)}>
                    {t("glossary.delete")}
                  </button>
                </div>
              )}
              {errors[term.id] !== undefined && (
                <p className="term-error">{termError(errors[term.id] ?? "", t)}</p>
              )}
            </div>
          );
        })}

      {at && (
        <div className="propose">
          <button
            type="button"
            className="mini"
            disabled={busy}
            onClick={() => glossary.propose(at.docId, at.sectionId)}
          >
            {here && "running" in here && here.running.total > 0
              ? t("glossary.proposing", here.running)
              : t("glossary.propose")}
          </button>
          {here && "proposed" in here && (
            <p className="muted" role="status">
              {t("glossary.proposed", { count: here.proposed })}
            </p>
          )}
          {here && "error" in here && (
            <div className="term-error" role="alert">
              <p>
                {settingsMessage(here.error, t) ??
                  t("glossary.proposeFailed", { message: here.error })}
              </p>
              {needsSettings(here.error) && (
                <button type="button" className="mini" onClick={onOpenSettings}>
                  {t("translate.openSettings")}
                </button>
              )}
            </div>
          )}
        </div>
      )}
      <p className="muted intro">{t("glossary.agentNote")}</p>
    </>
  );
}
