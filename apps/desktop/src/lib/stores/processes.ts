// Every process is read only while a screen that lists them is open.

import { getBackend } from "../api.ts";

const ask = (on: boolean) => void getBackend().then((b) => b.setAllProcesses(on)).catch(() => {});

/** For `onMount`: asks for every process, and stops asking when the screen closes. */
export function watchAllProcesses() {
  ask(true);
  return () => ask(false);
}
