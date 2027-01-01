import { useTranslation } from "react-i18next";
import { useMathPreview } from "../write/mathPreviewSetting";
import { EDITOR_FONT_DEFAULT, EDITOR_FONT_SIZES, useEditorFontSize } from "../write/editorFontSetting";

/** Settings: how the LaTeX editor helps while writing, and its font size. */
export function EditorSection() {
  const { t } = useTranslation();
  const preview = useMathPreview();
  const font = useEditorFontSize();
  return (
    <section>
      <h2 className="field-label">{t("settings.editor")}</h2>
      <p className="hint">{t("settings.editorFontHint")}</p>
      <div className="setting-row">
        <div className="setting-line">
          <select
            className="tsel"
            aria-label={t("settings.editorFont")}
            value={String(font.size)}
            onChange={(e) => font.set(Number(e.target.value))}
          >
            {EDITOR_FONT_SIZES.map((size) => (
              <option key={size} value={String(size)}>
                {size === EDITOR_FONT_DEFAULT ? t("settings.editorFontDefault", { size }) : t("settings.editorFontSize", { size })}
              </option>
            ))}
          </select>
        </div>
      </div>
      <p className="hint">{t("settings.mathPreviewHint")}</p>
      <label className="check">
        <input type="checkbox" checked={preview.on} onChange={(e) => preview.set(e.target.checked)} />
        {t("settings.mathPreview")}
      </label>
    </section>
  );
}
