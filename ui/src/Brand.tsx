/** The app's mark and name at the left of the title bar. The mark is the small-size cut of
 *  the app icon (src-tauri/icons/source/mark-small.svg): the translation laid over the original. */
export function Brand() {
  return (
    <span className="brand" data-tauri-drag-region>
      <svg className="brand-mark" viewBox="0 0 256 256" aria-hidden data-tauri-drag-region>
        <path d="M84 20H220V44H84Z M196 44H220V176H196Z" />
        <path
          fillRule="evenodd"
          d="M36 72H140L172 104V236H36Z M60 96V212H148V113.94L130.06 96Z"
        />
      </svg>
      <span className="brand-name" data-tauri-drag-region>
        PaperZ
      </span>
    </span>
  );
}
