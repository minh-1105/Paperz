import type { LogMessage } from "../api/generated";

/** An error of the last compile on a line (from 1) of the open file. */
export interface ErrorMark {
  line: number;
  message: string;
}

/** A file name as TeX wrote it in the log (`./main.tex`, `.\sec\intro.tex`), as the project
 *  names it: no leading `./`, forward slashes. */
export function cleanLogPath(file: string): string {
  let path = file.replace(/\\/g, "/");
  while (path.startsWith("./")) path = path.slice(2);
  return path;
}

const ABSOLUTE = /^(?:\/|[A-Za-z]:\/)/;

/** Whether the log's `logFile` is the project's `file`: the same after cleaning; an absolute
 *  path that ends with it; or a bare name (MiKTeX writes some so) equal to its name. */
function sameFile(logFile: string, file: string): boolean {
  const path = cleanLogPath(logFile);
  if (path === file) return true;
  if (ABSOLUTE.test(path)) return path.endsWith(`/${file}`);
  if (!path.includes("/")) return path === file.slice(file.lastIndexOf("/") + 1);
  return false;
}

/** The errors of the last compile that fall on lines of `file`, in the log's order. */
export function errorMarks(messages: readonly LogMessage[], file: string | null): ErrorMark[] {
  if (!file) return [];
  const marks: ErrorMark[] = [];
  for (const m of messages) {
    if (m.severity !== "error" || !m.file || !m.line) continue;
    if (sameFile(m.file, file)) marks.push({ line: m.line, message: m.message });
  }
  return marks;
}
