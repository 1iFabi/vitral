// Loads one of Seelen's own panels from the running app inside this widget, with the user's themes.
import { invoke, SeelenCommand, Settings } from "@seelen-ui/lib";

export async function loadPanel(name) {
  const base = `/svelte/${name}/`; // shortcut: internal path of Seelen 2.9, check it when Seelen updates
  const add = (tag, props) => document.head.appendChild(Object.assign(document.createElement(tag), props));
  add("base", { href: base }); // it asks for its translations with a relative address
  add("link", { rel: "stylesheet", href: base + "index.css" });
  const [themes, settings] = await Promise.all([invoke(SeelenCommand.StateGetThemes), Settings.getAsync()]);
  add("style", { textContent: settings.inner.activeThemes.map((id) => themes.find((t) => t.id === id)?.styles["@seelen/" + name] ?? "").join("\n") });
  await import(base + "index.js");
}
