/** The folder a file is in; the separators stay as they were. */
export function parentFolder(path: string): string {
  return path.slice(0, Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")));
}

/** The deepest folder holding both folders (absolute paths), written as in the first one, or
 *  `null` when there is none: other drives, or network paths that do not share host and
 *  share. Windows paths (with `\` or a drive letter) are compared without case. */
export function commonFolder(a: string, b: string): string | null {
  const windows = /\\|^[a-z]:/i.test(a);
  const split = (path: string) => path.replace(/[\\/]+$/, "").split(/[\\/]/);
  const left = split(a);
  const right = split(b);
  const fold = (part: string) => (windows ? part.toLowerCase() : part);
  let n = 0;
  while (n < left.length && n < right.length && fold(left[n] ?? "") === fold(right[n] ?? "")) n += 1;
  // `\\server\share` splits into two empty parts, then the host and the share.
  const network = /^[\\/]{2}/.test(a);
  if (n < (network ? 4 : 1)) return null;
  const separator = a.includes("\\") ? "\\" : "/";
  const shared = left.slice(0, n).join(separator);
  // A drive or the root alone needs its separator.
  return shared === "" || /^[a-z]:$/i.test(shared) ? shared + separator : shared;
}

/** Whether two absolute paths name the same file as written: separators of either kind,
 *  and without case for Windows paths (as in [`commonFolder`]). */
export function samePath(a: string, b: string): boolean {
  const windows = /\\|^[a-z]:/i.test(a);
  const plain = (path: string) => {
    const parts = path.replace(/[\\/]+$/, "").split(/[\\/]+/).join("/");
    return windows ? parts.toLowerCase() : parts;
  };
  return plain(a) === plain(b);
}

/** `path`, which is inside `folder`, relative to it with `/` between parts. */
export function relativeIn(folder: string, path: string): string {
  return path.slice(folder.length).split(/[\\/]/).filter(Boolean).join("/");
}
