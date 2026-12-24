// Seelen's own music panel, loaded from the running app, plus a double click on a player that brings its app forward.
import { invoke, SeelenCommand } from "@seelen-ui/lib";
import { openPlayer } from "../open-player.js";
import { loadPanel } from "../panel.js";

addEventListener("dblclick", async (e) => {
  const card = e.target.closest(".media-session");
  if (!card || e.target.closest("button, input")) return;
  const i = [...card.parentNode.children].indexOf(card), title = card.querySelector(".media-session-title").textContent;
  const players = await invoke(SeelenCommand.GetMediaSessions);
  await openPlayer(players[i]?.title === title ? players[i] : players.find((p) => p.title === title)); // the list may have just changed
});
await loadPanel("media-popup");
