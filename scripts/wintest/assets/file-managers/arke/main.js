// Arke answers with all of its windows, each with its tabs and their panes. The folder is the one
// of the pane in use, in the tab in front, of the window PecoFence asks about.
const active = (list) => (list || []).find((x) => x.active);

pf.fileManager.folder((answer, window) => {
  const state = JSON.parse(answer);
  if (state.v !== 1 || !state.windows) return null;
  // (A window the answer does not list, such as Properties, stands for the one Arke calls active.)
  const asked = state.windows.find((w) => parseInt(w.hwnd, 16) === window) || active(state.windows);
  const pane = active(active(asked?.tabs)?.panes);
  // Home, This PC, a search and an archive are no folders.
  return pane?.location?.kind === "folder" ? pane.location.path : null;
});
