import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { savedLanguage, setLanguage } from "../i18n";
import { LanguageSection } from "./LanguageSection";

afterEach(() => {
  act(() => setLanguage("vi"));
  localStorage.clear();
});

describe("LanguageSection", () => {
  it("changes the language of the app at once and remembers it", () => {
    render(<LanguageSection />);
    fireEvent.change(screen.getByRole("combobox", { name: "Ngôn ngữ" }), {
      target: { value: "en" },
    });
    expect(screen.getByRole("heading", { name: "Language" })).toBeTruthy();
    expect(document.documentElement.lang).toBe("en");
    expect(savedLanguage()).toBe("en");
  });

  it("is Vietnamese when nothing or nonsense is stored", () => {
    expect(savedLanguage()).toBe("vi");
    localStorage.setItem("paperz.language", "xx");
    expect(savedLanguage()).toBe("vi");
  });
});
