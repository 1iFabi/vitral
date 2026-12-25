import assert from "node:assert/strict";
import { crashed, turn } from "../src/recover-logic.js";
const w = (label, widgetId, monitorId, status = "Ready") => ({ label, widgetId, monitorId, status });
const bar = w("bar", "@seelen/fancy-toolbar", "A", "CrashedOnCreation");
const all = [w("h2", "@ifabi/vitral-ontop", "B"), w("h1", "@ifabi/vitral-ontop", "A"), bar, w("dock", "@seelen/weg", "A"), w("p", "@seelen/popup", null, "CrashedOnCreation")];
assert.deepEqual(crashed(all, "h1"), [bar]); // a popup has no screen to switch it on
assert.deepEqual(crashed(all, "h2"), []);
const helperDown = all.map((x) => (x.label === "h1" ? { ...x, status: "CrashedOnCreation" } : x));
assert.deepEqual(crashed(helperDown, "h2").map((x) => x.label), ["h1", "bar"]); // the other screen's helper takes over
assert.deepEqual(crashed(all.filter((x) => x !== bar), "h1"), []);
const s = { monitorsV3: { A: { byWidget: { "@seelen/fancy-toolbar": { enabled: true, size: 3 }, "@seelen/weg": { enabled: true } } } } };
turn(s, [bar, { ...bar, monitorId: "C" }], false);
assert.deepEqual(s.monitorsV3.A.byWidget, { "@seelen/fancy-toolbar": { enabled: false, size: 3 }, "@seelen/weg": { enabled: true } });
assert.equal(s.monitorsV3.C.byWidget["@seelen/fancy-toolbar"].enabled, false);
turn(s, [bar], true);
assert.equal(s.monitorsV3.A.byWidget["@seelen/fancy-toolbar"].enabled, true);
console.log("recover ok");
