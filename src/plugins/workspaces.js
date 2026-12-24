const row = workspaces.find((r) => r.some((w) => w.id === activeWorkspace));
if (!row) return null;
return Group({
  style: { display: "flex", alignItems: "center", gap: "5px", height: "100%" },
  content: row.map((w, i) => {
    const active = w.id === activeWorkspace;
    const used = w.windows.length > 0;
    const mark = active
      ? { width: "15px", height: "15px", backgroundColor: "var(--lc-on-accent)", clipPath: "__CLOVER__" }
      : used
        ? { width: "9px", height: "9px", backgroundColor: "currentColor", borderRadius: "3px" }
        : { width: "6px", height: "6px", backgroundColor: "currentColor", borderRadius: "50%", opacity: 0.5 };
    return Button({
      tooltip: w.name || "Escritorio " + (i + 1),
      onClick: "invoke(SeelenCommand.SwitchWorkspace, { workspaceId: '" + w.id + "' })",
      style: { display: "grid", placeItems: "center", padding: 0, width: "24px", height: "24px", borderRadius: "50%", backgroundColor: active ? "var(--lc-accent)" : "transparent" },
      content: Group({ style: mark, content: "" }),
    });
  }),
});
