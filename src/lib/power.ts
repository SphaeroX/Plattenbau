import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/** Mirrors `queue_cmds::ShutdownState`. */
export interface ShutdownState {
  armed: boolean;
  /** Seconds until Windows shuts down; `null` = nothing scheduled. */
  pendingSecs: number | null;
}

/** "Nach Abschluss herunterfahren": memory only, off after every start. */
export const shutdownGet = (): Promise<ShutdownState> => invoke("shutdown_get");
export const shutdownSet = (armed: boolean): Promise<ShutdownState> =>
  invoke("shutdown_set", { armed });
/** Stops a scheduled shutdown (`shutdown /a`). */
export const shutdownAbort = (): Promise<void> => invoke("shutdown_abort");

export function onShutdownChanged(cb: (s: ShutdownState) => void): Promise<UnlistenFn> {
  return listen<ShutdownState>("shutdown-changed", (e) => cb(e.payload));
}
