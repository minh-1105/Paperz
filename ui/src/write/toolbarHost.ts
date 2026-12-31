import { createContext } from "react";

/** Where the PDF pane's toolbar goes: a slot above the editor while the editor pane is shown,
 *  else `null` (the toolbar stays above the PDF). */
export const ToolbarHostContext = createContext<HTMLElement | null>(null);
