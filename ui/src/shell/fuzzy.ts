/** Matching for quick open: typed letters against names, with Vietnamese marks ignored. */

/** One character, compared without its marks or case; `đ` reads as `d`. */
function foldChar(c: string): string {
  const base = c.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  if (base === "đ") return "d";
  // A character that folds to nothing or to several stays as it is, so every index of the
  // folded text is still the index of the original character.
  return base.length === 1 ? base : c;
}

/** `text` lower-cased, without marks, `đ` → `d`; as long as `text`, index for index. */
export function fold(text: string): string {
  let out = "";
  for (let i = 0; i < text.length; i++) out += foldChar(text.charAt(i));
  return out;
}

export interface Match {
  /** Higher is better. */
  score: number;
  /** Indices into the matched text of the characters that matched. */
  marks: number[];
}

const TIER = 1000;
const isWordChar = (c: string) => /[\p{L}\p{N}]/u.test(c);
const range = (from: number, length: number) => Array.from({ length }, (_, i) => from + i);

/** How well `query` matches `text`: as typed at the start of a word (best), as typed
 *  anywhere, or its letters in order (spaces dropped); `null` when none. */
export function fuzzyMatch(query: string, text: string): Match | null {
  // Some Vietnamese keyboards type letter and marks apart (NFD); names are composed (NFC).
  const q = fold(query.normalize("NFC").trim());
  if (q === "") return { score: 0, marks: [] };
  const t = fold(text);

  let inside = -1;
  for (let at = t.indexOf(q); at !== -1; at = t.indexOf(q, at + 1)) {
    if (at === 0 || !isWordChar(t.charAt(at - 1))) {
      return { score: 3 * TIER - Math.min(TIER - 1, at), marks: range(at, q.length) };
    }
    if (inside === -1) inside = at;
  }
  if (inside !== -1) {
    return { score: 2 * TIER - Math.min(TIER - 1, inside), marks: range(inside, q.length) };
  }

  const letters = q.replace(/\s+/g, "");
  const marks: number[] = [];
  let from = 0;
  for (const c of letters) {
    const at = t.indexOf(c, from);
    if (at === -1) return null;
    marks.push(at);
    from = at + 1;
  }
  // `letters` is not empty, so neither is `marks`.
  const first = marks[0] ?? 0;
  const spread = (marks[marks.length - 1] ?? first) - first + 1 - marks.length;
  return { score: TIER - Math.min(TIER - 1, first + spread), marks };
}
