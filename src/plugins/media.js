if (!mediaSession) return null;
// Spotify tells Windows its pauses and songs up to 20 s late; Vitral Glass writes them at once (glass/src/song.rs).
// Same as believe() in status-logic.js: a module cannot import
const told = typeof song === "string" ? song.split("\n") : [];
const [at, playing, , , author, title, cover] = told;
const fresh = mediaSession.umid.toLowerCase().startsWith("spotify") && Date.now() - at < 5000;
const s = !fresh ? mediaSession : {
  umid: mediaSession.umid,
  playing: playing === "1",
  title: title || mediaSession.title,
  author: title ? author : mediaSession.author,
  thumbnail: title ? cover || (title === mediaSession.title ? mediaSession.thumbnail : null) : mediaSession.thumbnail,
};
const name = [s.author, s.title].filter((x) => x).join(" - ");
// A long name goes round like a sign: two copies in a row, moved by exactly one (keyframes in toolbar.css).
// shortcut: its width is estimated, a module cannot measure text; a name that just fits may move too
const width = [...name].reduce((w, c) => w + (c > "\u2e80" ? 16 : " .,:;'|!iljtfrI()[]-".includes(c) ? 5 : /[A-Zmw@&]/.test(c) ? 11 : 8.5), 0);
const long = width > 155;
const copy = Group({ style: { padding: long ? "0 40px 0 6px" : "0 12px 0 6px" }, content: name });
return Group({
  style: { display: "flex", alignItems: "center", gap: "8px", height: "100%" },
  content: [
    s.thumbnail
      ? Image({ path: s.thumbnail, version: s.title + s.author })
      : Icon({ name: "IoMusicalNotes" }),
    Button({
      tooltip: name,
      onClick: 'trigger("@ifabi/vitral-media-popup")',
      style: { display: "block", textAlign: "left", padding: 0, maxWidth: "170px", overflow: "hidden", whiteSpace: "nowrap", maskImage: "linear-gradient(90deg, transparent, #000 6px, #000 calc(100% - 12px), transparent)" },
      // !important because Extreme mode stops every animation
      content: long ? Group({ style: { display: "flex", width: "max-content", animation: "vitral-slide " + Math.round((width + 46) / 30) + "s linear infinite !important" }, content: [copy, copy] }) : copy,
    }),
    Button({
      onClick: "invoke(SeelenCommand.MediaTogglePlayPause, { id: " + JSON.stringify(s.umid) + " })",
      style: { display: "grid", placeItems: "center", padding: 0, width: "36px", height: "24px", borderRadius: "12px", backgroundColor: "var(--lc-accent)", color: "var(--lc-on-accent)" },
      content: Icon({ name: s.playing ? "IoPause" : "IoPlay" }),
    }),
  ],
});
