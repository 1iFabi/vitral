// Seelen's own user menu, but it reads your folders only when one is unfolded.
import { invoke, SeelenCommand } from "@seelen-ui/lib";
import { loadPanel } from "../panel.js";

// Keeps a panel from asking for the files of Desktop, Documents, etc. until the returned function is called: the first
// request makes Seelen index and watch all of them (48 s of a full core and 185 MB with 670k files on the Desktop).
function lazyFolders() {
  let asked = !!sessionStorage.folders;
  const send = window.fetch; // Tauri's messages go through it
  window.fetch = (url, options) => {
    if (!asked && String(url).endsWith("/" + SeelenCommand.GetUserFolderContent)) return Promise.resolve(new Response("[]", { headers: { "content-type": "application/json", "Tauri-Response": "ok" } }));
    return send(url, options);
  };
  return async () => {
    if (asked) return;
    asked = true;
    const lists = await Promise.all(["Desktop", "Downloads", "Documents", "Music", "Pictures", "Videos"].map((folderType) => invoke(SeelenCommand.GetUserFolderContent, { folderType })));
    // the lists reach the panel by event when the indexing ends; if it had already ended there is no event
    if (lists.some((l) => l.length)) { sessionStorage.folders = 1; location.reload(); }
  };
}

const readFolders = lazyFolders();
addEventListener("click", (e) => { if (e.target.closest(".user-directory-summary button")) readFolders(); }, true);
await loadPanel("user-menu");
