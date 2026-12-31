import { describe, expect, it } from "vitest";
import { bibEntries, labelsIn } from "./projectSources";

describe("labelsIn", () => {
  it("reads labels in order, skipping comments", () => {
    expect(labelsIn("\\label{a} % \\label{b}\n\\label{ fig:x }")).toEqual(["a", "fig:x"]);
  });
});

describe("bibEntries", () => {
  it("reads keys and titles, skipping @string", () => {
    const bib = '@article{k1,\n title = {A {B}\n c},}\n@String{x = "y"}\n@book{k2, title="Q"}';
    expect(bibEntries(bib)).toEqual([
      { key: "k1", title: "A B c" },
      { key: "k2", title: "Q" },
    ]);
  });

  it("gives an empty title when there is none", () => {
    expect(bibEntries("@misc{k3, author={z}, booktitle={No}}")).toEqual([{ key: "k3", title: "" }]);
  });

  it("skips comments and preambles in any case, and survives an unclosed title", () => {
    expect(bibEntries("@Comment{c, x}\n@PREAMBLE{p, y}\n@inproceedings{k4, title={Open")).toEqual([
      { key: "k4", title: "" },
    ]);
  });
});
