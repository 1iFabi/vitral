import assert from "node:assert/strict";
import { changedDefault as f } from "../src/audio-logic.js";
const d = (id, normal, calls) => ({ id, isDefaultMultimedia: normal, isDefaultCommunications: calls });
const headset = [d("h", true, true), d("s", false, false)];
assert.equal(f(null, headset), null);
assert.equal(f(headset, headset), null);
assert.equal(f(headset, [d("h", false, true), d("s", true, false)]), "s"); // picked the speakers
assert.equal(f(headset, [d("s", true, true)]), "s"); // headset off: Windows moved it
assert.equal(f(headset, [d("h", true, false), d("s", false, true)]), null); // only calls moved, on purpose
assert.equal(f(headset, []), null);
console.log("audio ok");
