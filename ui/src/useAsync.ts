import { useEffect, useState } from "react";

export type AsyncState<T> =
  | { status: "loading" }
  | { status: "done"; value: T }
  | { status: "failed"; message: string };

type Settled<T> = Exclude<AsyncState<T>, { status: "loading" }>;

/**
 * Runs `load` whenever `key` changes and returns its latest answer. While an answer for the
 * current `key` is pending, the state is `loading`. `reload` runs it again for the same key,
 * keeping the last answer until the new one arrives, so what is shown does not blink.
 */
export function useAsync<T>(
  load: () => Promise<T>,
  key: string,
): [AsyncState<T>, () => void] {
  const [round, setRound] = useState(0);
  const [settled, setSettled] = useState<{ key: string; tag: string; state: Settled<T> } | null>(
    null,
  );
  const tag = `${key}#${round}`;
  useEffect(() => {
    let current = true;
    load().then(
      (value) => current && setSettled({ key, tag, state: { status: "done", value } }),
      (error: unknown) =>
        current && setSettled({ key, tag, state: { status: "failed", message: String(error) } }),
    );
    return () => {
      current = false;
    };
    // `load` is a new closure every render; `tag` says when it must run again.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tag]);
  const state: AsyncState<T> =
    settled !== null && settled.key === key ? settled.state : { status: "loading" };
  return [state, () => setRound((r) => r + 1)];
}
