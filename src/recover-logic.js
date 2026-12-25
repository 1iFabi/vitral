const HELPER = "@ifabi/vitral-ontop";
/** The per-screen widgets Seelen gave up on. Only one helper gets them, or two would switch the same widget at once. */
export function crashed(widgets, me) {
  const first = widgets.filter((w) => w.widgetId === HELPER && w.status === "Ready").map((w) => w.label).sort()[0];
  return first === me ? widgets.filter((w) => w.monitorId && w.status === "CrashedOnCreation") : [];
}
/** Switches those widgets on or off on their own screen, keeping the rest of what is set there. */
export function turn(settings, lost, enabled) {
  for (const { monitorId, widgetId } of lost) {
    const { byWidget } = (settings.monitorsV3[monitorId] ??= { byWidget: {}, byWorkspace: {}, wallpaperCollection: null });
    byWidget[widgetId] = { ...byWidget[widgetId], enabled };
  }
}
