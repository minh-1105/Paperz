import { useEffect, useRef, useState } from "react";
import type { UpdateInfo, UpdateProgress } from "../api/generated";

/** What the updater needs; the app passes the Tauri commands. */
export interface UpdateApi {
  version: () => Promise<string>;
  /** The newer release, or `null`. */
  check: () => Promise<UpdateInfo | null>;
  download: (onProgress: (progress: UpdateProgress) => void) => Promise<void>;
  /** Installs what was downloaded and restarts the app. */
  install: () => Promise<void>;
}

export type UpdateState =
  | { status: "idle" | "checking" | "latest" }
  | { status: "checkFailed"; message: string }
  | { status: "available"; info: UpdateInfo; error?: string }
  | { status: "downloading"; info: UpdateInfo; progress: UpdateProgress }
  /** Downloaded, waiting for the user because something is still running. */
  | { status: "ready"; info: UpdateInfo; error?: string }
  | { status: "installing"; info: UpdateInfo };

export interface Updates {
  state: UpdateState;
  check: () => void;
  /** Downloads the update, then installs it at once unless the app is busy. */
  update: () => void;
  install: () => void;
  /** Hides the notice until the next check. */
  later: () => void;
  hidden: boolean;
  /** Checks by itself once a day. */
  auto: boolean;
  setAuto: (on: boolean) => void;
}

export const UPDATE_KEY = "paperz.update";
const DAY = 24 * 60 * 60 * 1000;

interface Stored {
  auto: boolean;
  /** When the last check got an answer, in ms. */
  last: number;
}

function load(): Stored {
  try {
    const raw = JSON.parse(localStorage.getItem(UPDATE_KEY) ?? "null") as Partial<Stored> | null;
    return {
      auto: raw?.auto !== false,
      last: typeof raw?.last === "number" ? raw.last : 0,
    };
  } catch {
    return { auto: true, last: 0 };
  }
}

function store(change: Partial<Stored>): void {
  try {
    localStorage.setItem(UPDATE_KEY, JSON.stringify({ ...load(), ...change }));
  } catch {
    // Storage full or blocked: only checked more often.
  }
}

/** Looks for a newer release when the app starts, at most once a day, and installs one when
 *  asked. `busy` is true while a restart would lose work; `beforeInstall` saves what is open
 *  and says whether that worked. */
export function useUpdate(
  api: UpdateApi,
  busy: boolean,
  beforeInstall: () => Promise<boolean>,
): Updates {
  const [state, setState] = useState<UpdateState>({ status: "idle" });
  const [hidden, setHidden] = useState(false);
  const [auto, setAutoState] = useState(() => load().auto);
  // Read when the download ends, which can be minutes after it started.
  const latest = useRef({ busy, beforeInstall });
  useEffect(() => {
    latest.current = { busy, beforeInstall };
  });

  const answered = (info: UpdateInfo | null) => {
    store({ last: Date.now() });
    setHidden(false);
    setState(info ? { status: "available", info } : { status: "latest" });
  };

  useEffect(() => {
    const kept = load();
    if (!kept.auto || Math.abs(Date.now() - kept.last) < DAY) return;
    // Offline, say: tried again at the next start, without a word.
    api.check().then(answered, () => {});
    // Once, when the app starts.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const check = () => {
    setState({ status: "checking" });
    api.check().then(answered, (e: unknown) =>
      setState({ status: "checkFailed", message: String(e) }),
    );
  };

  const installNow = async (info: UpdateInfo) => {
    if (!(await latest.current.beforeInstall())) {
      setState({ status: "ready", info, error: "not_saved" });
      return;
    }
    setState({ status: "installing", info });
    try {
      await api.install();
    } catch (e) {
      setState({ status: "ready", info, error: String(e) });
    }
  };

  const update = () => {
    if (state.status !== "available") return;
    const { info } = state;
    setState({ status: "downloading", info, progress: { done: 0, total: null } });
    api
      .download((progress) =>
        setState((s) => (s.status === "downloading" ? { ...s, progress } : s)),
      )
      .then(
        () => {
          if (latest.current.busy) setState({ status: "ready", info });
          else void installNow(info);
        },
        (e: unknown) => setState({ status: "available", info, error: String(e) }),
      );
  };

  return {
    state,
    check,
    update,
    install: () => {
      if (state.status === "ready") void installNow(state.info);
    },
    later: () => setHidden(true),
    hidden,
    auto,
    setAuto: (on) => {
      store({ auto: on });
      setAutoState(on);
    },
  };
}
