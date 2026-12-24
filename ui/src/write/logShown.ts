import { useState } from "react";
import type { ProjectCompile } from "../api/generated";

/** Whether the compile log under the PDF is shown ("1") or hidden ("0"); shown by default. */
export const LOG_KEY = "paperz.compileLog";

export function loadLogShown(storage: Storage = localStorage): boolean {
  try {
    return storage.getItem(LOG_KEY) !== "0";
  } catch {
    return true;
  }
}

export function saveLogShown(on: boolean, storage: Storage = localStorage): void {
  try {
    storage.setItem(LOG_KEY, on ? "1" : "0");
  } catch {
    // Storage full or blocked: the choice is only not remembered.
  }
}

/** A run that did not succeed, or gave errors: the log may be the only place saying why. */
const hasErrors = (result: ProjectCompile | null) =>
  result !== null &&
  (result.status !== "success" || result.messages.some((m) => m.severity === "error"));

/** The log's state for the last compile `result`: as the user last chose, except that a
 *  failed run, or one with errors, opens it (without changing that choice). */
export function useLogShown(result: ProjectCompile | null): { shown: boolean; toggle: () => void } {
  const [shown, setShown] = useState(() => hasErrors(result) || loadLogShown());
  const [seen, setSeen] = useState(result);
  if (result !== seen) {
    setSeen(result);
    setShown(hasErrors(result) || loadLogShown());
  }
  const toggle = () => {
    setShown(!shown);
    saveLogShown(!shown);
  };
  return { shown, toggle };
}
