import { createContext, type ReactNode } from "react";

/** Where the PDF toolbar goes instead of above its PDF: a slot above the editor, while both
 *  panes show, and what the row starts with there (the open file). */
export interface ToolbarHost {
  el: HTMLElement;
  lead?: ReactNode;
}

export const ToolbarHostContext = createContext<ToolbarHost | null>(null);
