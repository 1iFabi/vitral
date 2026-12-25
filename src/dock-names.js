// The dock's page only takes CSS, and Seelen puts no name in it for an app that is open. So the names travel as theme
// variables, in numbered places: --vitral-app-3 is the item's id and --vitral-name-3 its name (weg.css pairs them).
export const PLACES = 32;
const quoted = (s) => `"${s.replace(/[\u0000-\u001f\u007f]/g, " ").replace(/["\\]/g, "\\$&")}"`; // a CSS string
/** Puts the names of the dock's items in the theme's variables. False if they were all there already. */
export function putNames(vars, items) {
  const now = items.filter((i) => i.name).map((i) => [quoted(i.id), quoted(i.name)]), known = new Map();
  for (let n = 1; n <= PLACES; n++) if (vars[`--vitral-app-${n}`]) known.set(vars[`--vitral-app-${n}`], vars[`--vitral-name-${n}`]);
  if (now.slice(0, PLACES).every(([id, name]) => known.get(id) === name)) return false;
  // a closed app keeps its place while there is room: opening it again then writes nothing
  [...new Map([...now, ...[...known].filter(([id]) => !now.some((x) => x[0] === id))])].slice(0, PLACES)
    .forEach(([id, name], n) => { vars[`--vitral-app-${n + 1}`] = id; vars[`--vitral-name-${n + 1}`] = name; });
  return true;
}
