import { useTranslation } from "react-i18next";

interface Props {
  message: string;
  onReplace: () => void;
  onCancel: () => void;
}

/** Asked inline, under a block, before a translation you wrote is replaced. Not a modal. */
export function ReplaceBar({ message, onReplace, onCancel }: Props) {
  const { t } = useTranslation();
  return (
    // A click here must not reach the row: it would outline or pick the block again.
    <div
      className="notice confirm inline"
      role="group"
      aria-label={t("edit.replaceTitle")}
      onClick={(e) => e.stopPropagation()}
    >
      <p>{message}</p>
      <div className="confirm-actions">
        <button type="button" className="tbtn solid" onClick={onReplace}>
          {t("edit.replace")}
        </button>
        <button type="button" className="tbtn ghost" onClick={onCancel}>
          {t("edit.cancel")}
        </button>
      </div>
    </div>
  );
}
