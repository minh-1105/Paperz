import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { Icon, type IconName } from "./icons";

const ICONOIR: IconName[] = [
  "more",
  "original",
  "translated",
  "sideBySide",
  "link",
  "hideSource",
  "showSource",
  "exportAgain",
  "openProject",
  "log",
  "auto",
  "fitWidth",
  "zip",
  "statusOk",
  "statusFailed",
  "statusTimedOut",
  "statusInfo",
];

describe("Icon", () => {
  it.each(ICONOIR)("draws %s", (name) => {
    const { container } = render(<Icon name={name} />);
    const svg = container.querySelector("svg");
    expect(svg?.children.length ?? 0).toBeGreaterThan(0);
  });

  it("draws the dots of more filled, so they can be seen", () => {
    const { container } = render(<Icon name="more" />);
    const filled = container.querySelectorAll('[fill="currentColor"]');
    expect(filled.length).toBe(3);
  });
});
