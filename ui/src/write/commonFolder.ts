/** The folder a file is in; the separators stay as they were. */
export function parentFolder(path: string): string {
  return path.slice(0, Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")));
}

/** The deepest folder holding both folders (absolute paths), written as in the first one, or
 *  `null` when they share no more than a drive or the root. Windows paths (with `\` or a
 *  drive letter) are compared without case. */
export function commonFolder(a: string, b: string): string | null {
  const windows = /\\|^[a-z]:/i.test(a);
  const split = (path: string) => path.replace(/[\\/]+$/, "").split(/[\\/]/);
  const left = split(a);
  const right = split(b);
  const fold = (part: string) => (windows ? part.toLowerCase() : part);
  let n = 0;
  while (n < left.length && n < right.length && fold(left[n] ?? "") === fold(right[n] ?? "")) n += 1;
  const shared = left.slice(0, n);
  // The empty parts and `?` of `\\server\share` and `\\?\C:`, and a drive, name no folder.
  if (!shared.some((part) => part !== "" && part !== "?" && !/^[a-z]:$/i.test(part))) return null;
  return shared.join(a.includes("\\") ? "\\" : "/");
}
