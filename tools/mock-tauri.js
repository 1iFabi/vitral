const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"><rect width="9" height="9" fill="#e9ecd8"/><path d="M4.500 1l2 3.500-2 3.500-2-3.500z" fill="#567a2c"/></svg>`;
export const core = { convertFileSrc: () => "data:image/svg+xml," + encodeURIComponent(svg) + "#" };
export const window = { availableMonitors: async () => [], primaryMonitor: async () => ({ position: { x: 0, y: 0 }, size: { width: 2560, height: 1440 } }) };
