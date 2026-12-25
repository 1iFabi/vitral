import assert from "node:assert/strict";
import { PLACES, putNames } from "../src/dock-names.js";
const app = (id, name) => ({ id, name }), vars = { "--vitral-seed": "#123456" };
assert.equal(putNames(vars, [app("a", "Brave"), app("b", 'My "app" \\ 1\n'), app("s")]), true);
assert.deepEqual(vars, { "--vitral-seed": "#123456", "--vitral-app-1": '"a"', "--vitral-name-1": '"Brave"', "--vitral-app-2": '"b"', "--vitral-name-2": '"My \\"app\\" \\\\ 1 "' });
assert.equal(putNames(vars, [app("a", "Brave")]), false); // closed one: nothing to write
assert.equal(putNames(vars, [app("c", "Orca"), app("a", "Brave 2")]), true);
assert.deepEqual([1, 2, 3].map((n) => vars[`--vitral-name-${n}`]), ['"Orca"', '"Brave 2"', '"My \\"app\\" \\\\ 1 "']);
const many = Array.from({ length: PLACES + 5 }, (_, i) => app("m" + i, "M" + i));
assert.equal(putNames(vars, many), true);
assert.equal(putNames(vars, many), false); // more than fit: it must not write for ever
assert.equal(vars[`--vitral-app-${PLACES + 1}`], undefined);
console.log("dock names ok");
