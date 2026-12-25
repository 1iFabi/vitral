// Seelen's own music panel, loaded from the running app, plus a double click on a player that brings its app forward.
import { invoke, SeelenCommand, SeelenEvent, subscribe } from "@seelen-ui/lib";
import { openPlayer } from "../open-player.js";
import { loadPanel } from "../panel.js";
import { followPlayers } from "../song.js";

addEventListener("dblclick", async (e) => {
  const card = e.target.closest(".media-session");
  if (!card || e.target.closest("button, input")) return;
  const i = [...card.parentNode.children].indexOf(card), title = card.querySelector(".media-session-title").textContent;
  const players = await invoke(SeelenCommand.GetMediaSessions);
  await openPlayer(players[i]?.title === title ? players[i] : players.find((p) => p.title === title)); // the list may have just changed
});

// The panel listens through the one channel the page has (events_channel.js of the lib): its players come corrected
const panel = new Set();
const heard = followPlayers((players) => { for (const cb of panel) cb({ event: SeelenEvent.MediaSessions, id: 0, payload: players }); }, () => document.hasFocus());
await subscribe(SeelenEvent.MediaSessions, (e) => heard(e.payload));
const channel = globalThis[Symbol.for("@seelen-ui/lib/events-channel")], own = channel?.subscribe.bind(channel);
if (channel) channel.subscribe = async (event, cb) => {
  if (event !== SeelenEvent.MediaSessions) return own(event, cb);
  panel.add(cb);
  return () => panel.delete(cb);
};
heard(await invoke(SeelenCommand.GetMediaSessions));
await loadPanel("media-popup");
