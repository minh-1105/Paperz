import { useEffect, useRef, useState } from "react";
import type { ProjectCompile } from "../api/generated";

/** Compiling a project; App passes the Tauri command. */
export interface CompileApi {
  compile: (projectId: string) => Promise<ProjectCompile>;
}

export type CompileRun =
  | { status: "idle" }
  /** `last` is the previous answer, still shown while this compile runs. */
  | { status: "running"; last: ProjectCompile | null }
  | { status: "done"; result: ProjectCompile }
  /** `code`: `no_tex`, `main_missing`, `tool_missing:<program>`, `not_saved` or a message. */
  | { status: "error"; code: string };

export interface Compile {
  run: CompileRun;
  /** Bumped when a compile made a new preview PDF; reload it then. */
  previewVersion: number;
  /** Saves the open file, then compiles; a later call wins over an earlier one. */
  compile: () => void;
}

/** The compile of project `projectId`. `save` saves the editor's file first and resolves
 *  `false` when that failed, which stops the compile. */
export function useCompile(
  api: CompileApi,
  projectId: string | null,
  save: () => Promise<boolean>,
): Compile {
  const [state, setState] = useState<{ projectId: string; run: CompileRun } | null>(null);
  const [previewVersion, setPreviewVersion] = useState(0);
  const latest = useRef(0);
  const run: CompileRun =
    state && state.projectId === projectId ? state.run : { status: "idle" };

  const compile = () => {
    if (!projectId) return;
    const seq = ++latest.current;
    const last =
      run.status === "done" ? run.result : run.status === "running" ? run.last : null;
    const set = (next: CompileRun) => {
      if (latest.current === seq) setState({ projectId, run: next });
    };
    set({ status: "running", last });
    void save()
      .then((saved) => {
        if (!saved) {
          set({ status: "error", code: "not_saved" });
          return;
        }
        if (latest.current !== seq) return;
        return api.compile(projectId).then((result) => {
          if (latest.current !== seq) return;
          set({ status: "done", result });
          if (result.status === "success") setPreviewVersion((n) => n + 1);
        });
      })
      .catch((e: unknown) => {
        // A newer compile of this project stopped this one; its answer comes on its own.
        if (String(e) === "cancelled") return;
        set({ status: "error", code: String(e) });
      });
  };
  return { run, previewVersion, compile };
}

/** How long typing must stop before an auto compile. */
export const AUTO_COMPILE_MS = 1500;

/** Compiles `AUTO_COMPILE_MS` after `text` last changed while `enabled` and `dirty`. */
export function useAutoCompile(
  enabled: boolean,
  text: string | null,
  dirty: boolean,
  compile: () => void,
) {
  const compileRef = useRef(compile);
  useEffect(() => {
    compileRef.current = compile;
  });
  useEffect(() => {
    if (!enabled || !dirty || text === null) return;
    const timer = setTimeout(() => compileRef.current(), AUTO_COMPILE_MS);
    return () => clearTimeout(timer);
  }, [enabled, dirty, text]);
}
