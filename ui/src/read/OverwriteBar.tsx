import { useTranslation } from "react-i18next";

interface Props {
  /** How many of the section's translations the user wrote. */
  edited: number;
  onKeep: () => void;
  onReplace: () => void;
  onCancel: () => void;
}

/** Asked before translating a section again when it holds translations the user wrote:
 *  keep them, replace them, or do nothing. Inline, not a modal; Escape cancels (App). */
export function OverwriteBar({ edited, onKeep, onReplace, onCancel }: Props) {
  const { t } = useTranslation();
  return (
    <div className="notice confirm" role="group" aria-label={t("translate.again")}>
      <p>{t("translate.editedAsk", { count: edited })}</p>
      <div className="confirm-actions">
        <button type="button" className="tbtn solid" onClick={onKeep}>
          {t("translate.keepEdited")}
        </button>
        <button type="button" className="tbtn" onClick={onReplace}>
          {t("translate.replaceEdited")}
        </button>
        <button type="button" className="tbtn ghost" onClick={onCancel}>
          {t("translate.cancel")}
        </button>
      </div>
    </div>
  );
}
