import { invoke, SeelenCommand } from "@seelen-ui/lib";
import { playerWindow } from "./status-logic.js";

/** Brings the app that is playing to the front. Seelen asks the user for permission the first time. */
export async function openPlayer(player) {
  if (!player) return;
  const w = playerWindow(player, await invoke(SeelenCommand.GetUserAppWindows));
  if (w) return invoke(SeelenCommand.WegToggleWindowState, { id: w.id, wasFocused: false });
  return invoke(SeelenCommand.OpenFile, { path: `shell:AppsFolder\\${player.umid}` }); // hidden in the tray
}
