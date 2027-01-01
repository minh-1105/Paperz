import { maskComments } from "./latexLanguage";

/** KaTeX macros: a command name with its backslash, and what it expands to (`#1`… for its
 *  arguments). */
export type MathMacros = Record<string, string>;

const DEFINITION = new RegExp(
  [
    // \newcommand{\x}[n]{…}, \renewcommand\x{…}, \providecommand*{\x}[n][default]{…}
    "\\\\(?:new|renew|provide)command\\*?\\s*(?:\\{\\s*(\\\\[A-Za-z@]+)\\s*\\}|(\\\\[A-Za-z@]+))\\s*(?:\\[\\d\\])?\\s*(\\[)?",
    // \DeclareMathOperator{\x}{…}, starred for limits under and over it
    "\\\\DeclareMathOperator(\\*)?\\s*\\{\\s*(\\\\[A-Za-z@]+)\\s*\\}",
    // \def\x#1#2{…}
    "\\\\def\\s*(\\\\[A-Za-z@]+)(?:#\\d)*",
  ].join("|"),
  "g",
);

/** The text of the brace group starting at or after `at` (spaces before it skipped), without
 *  its braces; null when there is none or it is never closed. `\{` and `\}` do not count. */
function groupAt(text: string, at: number): string | null {
  let i = at;
  while (i < text.length && /\s/.test(text[i] ?? "")) i++;
  if (text[i] !== "{") return null;
  let depth = 0;
  for (let j = i; j < text.length; j++) {
    const ch = text[j];
    if (ch === "\\") j++;
    else if (ch === "{") depth++;
    else if (ch === "}" && --depth === 0) return text.slice(i + 1, j);
  }
  return null;
}

/** The commands `text` defines, as KaTeX macros: \newcommand, \renewcommand, \providecommand
 *  (not those with a default for an optional argument, which KaTeX macros cannot take),
 *  \DeclareMathOperator(*) as `\operatorname(*)`, and \def. Definitions in comments are
 *  skipped; of two with one name, the later wins. */
export function mathMacros(text: string): MathMacros {
  const masked = maskComments(text);
  const macros: MathMacros = {};
  for (const m of masked.matchAll(DEFINITION)) {
    const end = (m.index ?? 0) + m[0].length;
    const command = m[1] ?? m[2];
    if (command) {
      if (m[3]) continue;
      const body = groupAt(masked, end);
      if (body !== null) macros[command] = body;
      continue;
    }
    const operator = m[5];
    if (operator) {
      const body = groupAt(masked, end);
      if (body !== null) macros[operator] = `\\operatorname${m[4] ?? ""}{${body}}`;
      continue;
    }
    const defined = m[6];
    if (defined) {
      const body = groupAt(masked, end);
      if (body !== null) macros[defined] = body;
    }
  }
  return macros;
}
