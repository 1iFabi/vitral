import * as tauri from "@seelen-ui/lib/tauri";
import { believe, parseSong } from "./status-logic.js";

const FILE = "C:\\ProgramData\\Vitral\\song.svg"; // plain text; why there: glass/src/song.rs
/** Keeps `then` told of the players, Spotify's corrected by Vitral Glass. Returns the function to call with Seelen's list. */
export function followPlayers(then, wanted = () => true) {
  let players = [], song = null, was = "";
  const tell = () => then(believe(players, song));
  setInterval(async () => {
    if (!wanted() || !players.some((p) => /^spotify/i.test(p.umid))) return;
    song = parseSong(await fetch(tauri.core.convertFileSrc(FILE), { cache: "no-store" }).then((r) => (r.ok ? r.text() : "")).catch(() => ""));
    const now = song && Date.now() - song.at < 5000 ? JSON.stringify({ ...song, at: 0 }) : "";
    if (now !== was) { was = now; tell(); }
  }, 250);
  return (list) => { players = list; tell(); };
}
