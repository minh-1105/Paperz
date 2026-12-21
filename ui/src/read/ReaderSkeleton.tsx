import { useTranslation } from "react-i18next";
import { Loading, Skeleton } from "../components/ui/skeleton-clean";

const PARAGRAPHS = [
  ["100%", "96%", "99%", "62%"],
  ["98%", "100%", "94%", "97%", "40%"],
  ["100%", "95%", "71%"],
];

/** Stands in for a section while it loads: two columns of lines where the text will be. */
export function ReaderSkeleton() {
  const { t } = useTranslation();
  const column = (
    <div>
      <Skeleton width="58%" height={20} />
      {PARAGRAPHS.map((lines, i) => (
        <div key={i}>
          {lines.map((width, j) => (
            <Skeleton key={j} width={width} height={11} line={27} />
          ))}
        </div>
      ))}
    </div>
  );
  return (
    <Loading className="sheet-skeleton" label={t("reader.loading")}>
      {column}
      {column}
    </Loading>
  );
}
