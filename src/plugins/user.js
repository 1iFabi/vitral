return Button({
  // no tooltip: so near the left edge, Seelen shows it on the next screen
  onClick: 'trigger("@ifabi/vitral-user-menu")',
  style: { display: "grid", placeItems: "center", padding: 0, width: "28px", height: "28px", borderRadius: "50%", overflow: "hidden" },
  content: user.profilePicturePath ? Image({ path: user.profilePicturePath }) : Icon({ name: "FaRegCircleUser" }),
});
