import { useTranslation } from "react-i18next";
import { Icon } from "../shell/icons";

/** The file in the editor, at the start of the toolbar above it: the side panel is closed
 *  most of the time, so the row says what is being edited. */
export function FileChip({ path, dirty }: { path: string | null; dirty: boolean }) {
  const { t } = useTranslation();
  if (!path) return null;
  const name = path.split(/[\\/]/).pop() || path;
  return (
    <span className="file-chip" title={path}>
      <Icon name="tex" size={14} />
      <span className="name">{name}</span>
      {dirty && (
        <span className="unsaved" role="img" aria-label={t("files.unsaved")}>
          •
        </span>
      )}
    </span>
  );
}
