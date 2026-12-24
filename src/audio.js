// Discord on "Default" may follow any of Windows' default devices, so a change of the normal one moves the others too.
import { invoke, SeelenCommand, SeelenEvent, subscribe } from "@seelen-ui/lib";
import { changedDefault } from "./audio-logic.js";

export async function startAudio() {
  let last = null;
  const check = (kinds) => {
    kinds.forEach((devices, i) => {
      const id = changedDefault(last?.[i], devices);
      if (id) for (const role of ["console", "communications"]) invoke(SeelenCommand.MediaSetDefaultDevice, { id, role }).catch(console.error);
    });
    last = kinds;
  };
  await subscribe(SeelenEvent.MediaDevices, ({ payload }) => check(payload));
  last ??= await invoke(SeelenCommand.GetMediaDevices);
}
