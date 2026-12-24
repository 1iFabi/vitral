/** Windows keeps three defaults per direction. When the normal one changes, the other two must become the same. */
export function changedDefault(before, now) {
  const normal = now.find((d) => d.isDefaultMultimedia), was = before?.find((d) => d.isDefaultMultimedia);
  return was && normal && normal.id !== was.id ? normal.id : null;
}
