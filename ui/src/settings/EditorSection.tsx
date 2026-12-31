import { useTranslation } from "react-i18next";
import { useMathPreview } from "../write/mathPreviewSetting";

/** Settings: how the LaTeX editor helps while writing. */
export function EditorSection() {
  const { t } = useTranslation();
  const preview = useMathPreview();
  return (
    <section>
      <h2 className="field-label">{t("settings.editor")}</h2>
      <p className="hint">{t("settings.mathPreviewHint")}</p>
      <label className="check">
        <input type="checkbox" checked={preview.on} onChange={(e) => preview.set(e.target.checked)} />
        {t("settings.mathPreview")}
      </label>
    </section>
  );
}
