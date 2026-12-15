import { useTranslation } from "react-i18next";
import type { SetAside } from "../api/generated";
import { RichText } from "../richText";
import { Icon } from "../shell/icons";
import type { AsyncState } from "../useAsync";

interface Props {
  entries: AsyncState<SetAside[]>;
  /** Put this translation on a block the user picks. */
  onReuse: (entry: SetAside) => void;
  onDrop: (entry: SetAside) => void;
}

/** Translations a re-import set aside because their original text changed: use one again on
 *  a block you pick, or drop it. Rendered inside a `SidePanel`. */
export function SetAsidePanel({ entries, onReuse, onDrop }: Props) {
  const { t } = useTranslation();
  return (
    <>
      <p className="muted intro">{t("aside.intro")}</p>
      {entries.status === "failed" && (
        <p className="muted">{t("aside.loadFailed", { message: entries.message })}</p>
      )}
      {entries.status === "done" && entries.value.length === 0 && (
        <p className="muted">{t("aside.empty")}</p>
      )}
      {entries.status === "done" &&
        entries.value.map((entry) => (
          <div key={entry.id} className="aside-item">
            <div className="ctx">
              {entry.section_id
                ? t("aside.where", { block: entry.block_id, section: entry.section_id })
                : t("aside.gone", { block: entry.block_id })}
            </div>
            <div className="v">
              <RichText text={entry.translation.text} view={entry} />
            </div>
            <div className="ctx" title={t("aside.original")}>
              <RichText text={entry.source_text} view={entry} />
            </div>
            <div className="acts">
              <button type="button" className="mini" onClick={() => onReuse(entry)}>
                <Icon name="undo" size={12} />
                {t("aside.reuse")}
              </button>
              <button type="button" className="mini" onClick={() => onDrop(entry)}>
                {t("aside.drop")}
              </button>
            </div>
          </div>
        ))}
    </>
  );
}
