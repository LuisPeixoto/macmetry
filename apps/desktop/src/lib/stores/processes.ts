// Every process is read only while a screen that lists them is open.

import { getBackend } from "../api.ts";

const ask = (on: boolean) => void getBackend().then((b) => b.setAllProcesses(on)).catch(() => {});

/** How many are asking: a screen and a request to quit can both want them, and one leaving must not stop the other. */
let watching = 0;

/** For `onMount`: asks for every process, and stops asking when the last one asking is gone. */
export function watchAllProcesses() {
  if (watching++ === 0) ask(true);
  let done = false;
  return () => {
    if (done) return;
    done = true;
    if (--watching === 0) ask(false);
  };
}
