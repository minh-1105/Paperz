import { useRef, useState } from "react";
import type { StoredTerm, TermInput, TermsReport } from "../api/generated";
import { useAsync, type AsyncState } from "../useAsync";

/** The commands the glossary uses; App passes the Tauri ones, tests pass mocks. */
export interface GlossaryApi {
  list: () => Promise<StoredTerm[]>;
  add: (input: TermInput) => Promise<StoredTerm>;
  approve: (id: number) => Promise<StoredTerm>;
  reject: (id: number) => Promise<StoredTerm>;
  remove: (id: number) => Promise<void>;
  propose: (
    docId: string,
    sectionId: string,
    onProgress: (done: number, total: number) => void,
  ) => Promise<TermsReport>;
}

/** The last proposal run, for the section it read. */
export type ProposeState =
  | { docId: string; sectionId: string; running: { done: number; total: number } }
  | { docId: string; sectionId: string; proposed: number }
  | { docId: string; sectionId: string; error: string };

export interface Glossary {
  terms: AsyncState<StoredTerm[]>;
  /** Terms waiting for the user, for the rail badge. */
  pending: number;
  /** A failed action on a term, as the command's error (a code or a message), by term id. */
  errors: Record<number, string>;
  /** Why the last add failed, as the command's error. */
  addError: string | null;
  approve: (id: number) => void;
  reject: (id: number) => void;
  remove: (id: number) => void;
  /** Resolves `true` once the term is stored. */
  add: (input: TermInput) => Promise<boolean>;
  /** Starts a proposal run, unless one is running. */
  propose: (docId: string, sectionId: string) => void;
  proposal: ProposeState | null;
}

function without(errors: Record<number, string>, id: number): Record<number, string> {
  return Object.fromEntries(Object.entries(errors).filter(([key]) => Number(key) !== id));
}

/** The glossary's terms and what the user and the Terminology agent do with them. Held by App,
 *  so the rail badge counts pending terms while the panel is closed. */
export function useGlossary(api: GlossaryApi): Glossary {
  const [terms, reload] = useAsync(api.list, "glossary");
  const [errors, setErrors] = useState<Record<number, string>>({});
  const [addError, setAddError] = useState<string | null>(null);
  const [proposal, setProposal] = useState<ProposeState | null>(null);
  const running = useRef(false);

  const act = (id: number, run: (id: number) => Promise<unknown>) => {
    setErrors((e) => without(e, id));
    run(id).then(reload, (error: unknown) => {
      setErrors((e) => ({ ...e, [id]: String(error) }));
      reload();
    });
  };

  return {
    terms,
    pending: terms.status === "done" ? terms.value.filter((t) => t.status === "pending").length : 0,
    errors,
    addError,
    approve: (id) => act(id, api.approve),
    reject: (id) => act(id, api.reject),
    remove: (id) => act(id, api.remove),
    add: (input) =>
      api.add(input).then(
        () => {
          setAddError(null);
          reload();
          return true;
        },
        (error: unknown) => {
          setAddError(String(error));
          return false;
        },
      ),
    propose: (docId, sectionId) => {
      if (running.current) return;
      running.current = true;
      const at = { docId, sectionId };
      setProposal({ ...at, running: { done: 0, total: 0 } });
      api
        .propose(docId, sectionId, (done, total) =>
          setProposal({ ...at, running: { done, total } }),
        )
        .then(
          (report) => setProposal({ ...at, proposed: report.proposed.length }),
          (error: unknown) => setProposal({ ...at, error: String(error) }),
        )
        .finally(() => {
          running.current = false;
          reload();
        });
    },
    proposal,
  };
}
