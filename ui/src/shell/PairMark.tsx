import { useTranslation } from "react-i18next";

/** The text badge of a project that pairs an original with its translation. */
export function PairMark() {
  const { t } = useTranslation();
  const label = t("projects.pairMark");
  return (
    <span className="tag pair-mark" title={label} aria-label={label}>
      {label}
    </span>
  );
}
