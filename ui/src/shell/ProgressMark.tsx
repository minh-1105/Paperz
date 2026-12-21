interface Props {
  done: number;
  total: number;
}

/** How far a paper or a section is translated, by shape: an empty ring, a slice that grows,
 *  a full disc with a check. Decorative: the numbers are next to it or in its title. */
export function ProgressMark({ done, total }: Props) {
  if (total <= 0) return <span className="pmark none" aria-hidden />;
  if (done >= total) {
    return (
      <span className="pmark full" aria-hidden>
        ✓
      </span>
    );
  }
  // A started section never looks empty, nor an unfinished one full.
  if (done === 0) return <span className="pmark empty" aria-hidden />;
  const share = Math.min(92, Math.max(8, (done / total) * 100));
  return (
    <span className="pmark" style={{ "--share": `${share}%` } as React.CSSProperties} aria-hidden />
  );
}

/** The same as a bar, for a whole paper or an import. */
export function Meter({ done, total }: Props) {
  return (
    <span className="meter" aria-hidden>
      <span style={{ width: `${total > 0 ? (done / total) * 100 : 0}%` }} />
    </span>
  );
}
