const nav = typeof navigator === "undefined" ? null : navigator;

/** File name of a path or `file://` URL from the file dialog. */
export function pickedName(path: string): string {
  const file = path.split("/").pop() ?? path;
  return path.startsWith("file://") ? decodeURIComponent(file) : file;
}

/** iPhone or iPad. iPadOS reports a Mac user agent, but only it has touch.
 *  In `vite dev`, `?ios` forces it on for UI work in a desktop browser. */
export const isIOS =
  !!nav &&
  (/iPhone|iPad|iPod/.test(nav.userAgent) ||
    (/Macintosh/.test(nav.userAgent) && nav.maxTouchPoints > 1) ||
    (import.meta.env.DEV && new URLSearchParams(location.search).has("ios")));
