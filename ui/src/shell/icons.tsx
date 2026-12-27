/** Line icons for the shell: 24-unit grid, 1.5 stroke, drawn in the current text colour.
 *  Shapes from the approved prototype's icon sprite, and from Iconoir (regular set, MIT,
 *  © 2021 Luca Burgio, https://github.com/iconoir-icons/iconoir; licence in ICONOIR-LICENSE
 *  beside this file), each marked with its Iconoir name. */

export type IconName =
  | "panel"
  | "library"
  | "contents"
  | "files"
  | "read"
  | "write"
  | "layout"
  | "chevron"
  | "swap"
  | "plus"
  | "settings"
  | "aside"
  | "undo"
  | "search"
  | "glossary"
  | "check"
  | "x"
  | "more"
  | "tex"
  | "folder"
  | "fileAdd"
  | "upload"
  | "edit"
  | "minus"
  | "play"
  | "download"
  | "back"
  | "toRight"
  | "toLeft"
  | "original"
  | "translated"
  | "sideBySide"
  | "link"
  | "hideSource"
  | "showSource"
  | "exportAgain"
  | "openProject"
  | "log"
  | "auto"
  | "fitWidth"
  | "zip"
  | "statusOk"
  | "statusFailed"
  | "statusTimedOut"
  | "statusInfo"
  | "lock";

const PATHS: Record<IconName, React.ReactNode> = {
  // Iconoir: lock
  lock: (
    <path d="M16 12h1.4a.6.6 0 0 1 .6.6v6.8a.6.6 0 0 1-.6.6H6.6a.6.6 0 0 1-.6-.6v-6.8a.6.6 0 0 1 .6-.6H8m8 0V8c0-1.33-.8-4-4-4S8 6.67 8 8v4m8 0H8" />
  ),
  search: (
    <>
      <circle cx="11" cy="11" r="6.5" />
      <path d="m20 20-4.3-4.3" />
    </>
  ),
  glossary: (
    <>
      <path d="M5 4h11a3 3 0 0 1 3 3v13H8a3 3 0 0 1-3-3z" />
      <path d="M5 17a3 3 0 0 1 3-3h11" />
      <path d="m9 11 2-5 2 5M9.7 9.4h2.6" />
    </>
  ),
  // Iconoir: more-horiz, with dots of radius 1.25 instead of 0.5: at 14 px its own dots
  // are about 1.5 px wide and the button looked empty.
  more: (
    <>
      <path fill="currentColor" d="M20 13.25a1.25 1.25 0 1 0 0-2.5 1.25 1.25 0 0 0 0 2.5Z" />
      <path fill="currentColor" d="M12 13.25a1.25 1.25 0 1 0 0-2.5 1.25 1.25 0 0 0 0 2.5Z" />
      <path fill="currentColor" d="M4 13.25a1.25 1.25 0 1 0 0-2.5 1.25 1.25 0 0 0 0 2.5Z" />
    </>
  ),
  check: <path d="m5 12 5 5 9-10" />,
  tex: (
    <>
      <path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z" />
      <path d="M14 3v5h5M9 13h6M12 13v5" />
    </>
  ),
  folder: (
    <path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
  ),
  fileAdd: (
    <>
      <path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z" />
      <path d="M14 3v5h5M12 11v6M9 14h6" />
    </>
  ),
  upload: <path d="M12 15V4M7 9l5-5 5 5M5 15v4h14v-4" />,
  edit: (
    <>
      <path d="M4 20h4L19 9l-4-4L4 16z" />
      <path d="m13 7 4 4" />
    </>
  ),
  x: <path d="M6 6l12 12M18 6 6 18" />,
  aside: (
    <>
      <rect x="3" y="4" width="18" height="5" rx="1" />
      <path d="M5 9v10a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V9M10 13h4" />
    </>
  ),
  undo: (
    <>
      <path d="M9 14 4 9l5-5" />
      <path d="M4 9h10a6 6 0 0 1 0 12h-3" />
    </>
  ),
  panel: (
    <>
      <rect x="3" y="4" width="18" height="16" rx="2" />
      <path d="M9 4v16" />
    </>
  ),
  library: (
    <>
      <path d="M4 4h4v16H4zM10 4h4v16h-4z" />
      <path d="m16 5 3.6-.8 2.4 15.6-3.6.8z" />
    </>
  ),
  contents: (
    <>
      <path d="M9 6h11M9 12h11M9 18h11" />
      <circle cx="4.5" cy="6" r=".8" />
      <circle cx="4.5" cy="12" r=".8" />
      <circle cx="4.5" cy="18" r=".8" />
    </>
  ),
  files: (
    <>
      <path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z" />
      <path d="M14 3v5h5" />
    </>
  ),
  read: (
    <path d="M3 5h6a3 3 0 0 1 3 3v12a2 2 0 0 0-2-2H3zM21 5h-6a3 3 0 0 0-3 3v12a2 2 0 0 1 2-2h7z" />
  ),
  write: <path d="M8 7 3 12l5 5M16 7l5 5-5 5M14 4l-4 16" />,
  layout: (
    <>
      <rect x="3" y="4" width="18" height="16" rx="2" />
      <path d="M12 4v16" />
    </>
  ),
  chevron: <path d="m6 9 6 6 6-6" />,
  swap: <path d="M7 4 3 8l4 4M3 8h14M17 12l4 4-4 4M21 16H7" />,
  plus: <path d="M12 5v14M5 12h14" />,
  minus: <path d="M5 12h14" />,
  play: <path d="M8 5v14l11-7z" />,
  download: <path d="M12 4v11M7 10l5 5 5-5M5 19h14" />,
  back: <path d="M10 6 4 12l6 6M4 12h16" />,
  toRight: <path d="M5 12h14M13 6l6 6-6 6" />,
  toLeft: <path d="M19 12H5M11 6l-6 6 6 6" />,
  settings: (
    <>
      <path d="M4 7h9M17 7h3M4 17h3M11 17h9" />
      <circle cx="15" cy="7" r="2" />
      <circle cx="9" cy="17" r="2" />
    </>
  ),
  // Iconoir: page
  original: (
    <>
      <path d="M4 21.4V2.6c0-.33.27-.6.6-.6h11.65c.16 0 .31.06.42.18l3.15 3.14c.11.12.18.27.18.43V21.4c0 .33-.27.6-.6.6H4.6a.6.6 0 0 1-.6-.6Z" />
      <path d="M8 10h8M8 18h8M8 14h4M16 2v3.4c0 .33.27.6.6.6H20" />
    </>
  ),
  // Iconoir: translate
  translated: (
    <>
      <path d="M2 5h7m7 0h-2.5M9 5h4.5M9 5V3m4.5 2c-.82 2.74-2.54 5.32-4.5 7.59M4 17.5c1.59-1.36 3.38-3.03 5-4.91m0 0C8 11.5 6.4 9.3 6 8.5m3 4.09 3 2.91" />
      <path d="m13.5 21 1.14-3m6.86 3-1.14-3m-5.72 0 2.86-7.5 2.86 7.5m-5.72 0h5.72" />
    </>
  ),
  // Iconoir: view-columns-2
  sideBySide: (
    <path d="M12 3h8.4c.33 0 .6.27.6.6v16.8a.6.6 0 0 1-.6.6H12m0-18H3.6a.6.6 0 0 0-.6.6v16.8c0 .33.27.6.6.6H12m0-18v18" />
  ),
  // Iconoir: link
  link: (
    <>
      <path d="M14 12c0-2.49-2.32-5-5.14-5H7.14C4.3 7 2 9.24 2 12c0 2.38 1.71 4.37 4 4.87.37.08.75.13 1.14.13" />
      <path d="M10 12c0 2.49 2.32 5 5.14 5h1.72C19.7 17 22 14.76 22 12c0-2.38-1.71-4.37-4-4.88A5.3 5.3 0 0 0 16.86 7" />
    </>
  ),
  // Iconoir: sidebar-collapse
  hideSource: (
    <>
      <path d="M19 21H5a2 2 0 0 1-2-2V5c0-1.1.9-2 2-2h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2Z" />
      <path d="M7.25 10 5.5 12l1.75 2M9.5 21V3" />
    </>
  ),
  // Iconoir: sidebar-expand
  showSource: (
    <>
      <path d="M19 21H5a2 2 0 0 1-2-2V5c0-1.1.9-2 2-2h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2Z" />
      <path d="M9.5 21V3M5.5 10l1.75 2-1.75 2" />
    </>
  ),
  // Iconoir: refresh-double
  exportAgain: (
    <>
      <path d="M21.17 8A10 10 0 0 0 2.05 11" />
      <path d="M17 8h4.4c.33 0 .6-.27.6-.6V3" />
      <path d="M2.88 16A10 10 0 0 0 22 13" />
      <path d="M7.05 16h-4.4a.6.6 0 0 0-.6.6V21" />
    </>
  ),
  // Iconoir: open-new-window
  openProject: (
    <>
      <path d="M21 3h-6m6 0-9 9m9-9v6" />
      <path d="M21 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5c0-1.1.9-2 2-2h6" />
    </>
  ),
  // Iconoir: terminal
  log: <path d="M13 17h7M5 7l5 5-5 5" />,
  // Iconoir: flash
  auto: <path d="M13 10V3L5 14h6v7l8-11h-6Z" />,
  // Iconoir: arrow-separate
  fitWidth: <path d="m8 7-5 5 5 5M16 7l5 5-5 5" />,
  // Iconoir: archive
  zip: (
    <>
      <path d="M7 6h10M7 9h10M9 17h6" />
      <path d="M3 12h-.4a.6.6 0 0 0-.6.6v8.8c0 .33.27.6.6.6h18.8c.33 0 .6-.27.6-.6v-8.8a.6.6 0 0 0-.6-.6H21M3 12V2.6c0-.33.27-.6.6-.6h16.8c.33 0 .6.27.6.6V12M3 12h18" />
    </>
  ),
  // Iconoir: check-circle
  statusOk: (
    <>
      <path d="m7 12.5 3 3 7-7" />
      <circle cx="12" cy="12" r="10" />
    </>
  ),
  // Iconoir: xmark-circle
  statusFailed: (
    <>
      <path d="M9.17 14.83 12 12m2.83-2.83L12 12m0 0L9.17 9.17M12 12l2.83 2.83" />
      <circle cx="12" cy="12" r="10" />
    </>
  ),
  // Iconoir: clock
  statusTimedOut: (
    <>
      <path d="M12 6v6h6" />
      <circle cx="12" cy="12" r="10" />
    </>
  ),
  // Iconoir: info-circle
  statusInfo: (
    <>
      <path d="M12 11.5v5M12 7.51l.01-.01" />
      <circle cx="12" cy="12" r="10" />
    </>
  ),
};

export function Icon({ name, size = 16 }: { name: IconName; size?: number }) {
  return (
    <svg
      className="icon"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.5}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden
    >
      {PATHS[name]}
    </svg>
  );
}
