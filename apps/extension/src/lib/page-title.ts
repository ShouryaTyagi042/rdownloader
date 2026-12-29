/** Finds the title of a video from the page around it. Runs in the content script. */
import { cleanPageTitle, siteNamesOf, tidy, usefulTitle } from "./title";

const HEADINGS = "h1, h2, h3, h4, h5, h6, figcaption";

function meta(doc: Document, property: string): string {
  const el = doc.querySelector(`meta[property="${property}"], meta[name="${property}"]`);
  return tidy(el?.getAttribute("content"));
}

/** The title of a page about one video. */
export function pageTitle(doc: Document): string | null {
  const names = [meta(doc, "og:site_name"), ...siteNamesOf(doc.location.hostname)];
  const og = cleanPageTitle(meta(doc, "og:title"), names);
  const tab = cleanPageTitle(doc.title, names);
  // The heading has no site name in it, but only counts if it is the page's
  // subject rather than a logo: then the page title repeats it.
  const heading = [...doc.querySelectorAll("h1")]
    .map((h) => usefulTitle(h.textContent))
    .find((h) => h !== null && [og, tab].some((t) => t.toLowerCase().includes(h.toLowerCase())));
  return heading ?? usefulTitle(og) ?? usefulTitle(tab);
}

/** The video the page is about: the only one, or one much larger than the rest. */
export function mainVideo(videos: readonly HTMLMediaElement[]): HTMLMediaElement | null {
  const bySize = videos
    .map((el) => {
      const box = el.getBoundingClientRect();
      return { el, area: box.width * box.height };
    })
    .sort((a, b) => b.area - a.area);
  const [first, second] = bySize;
  if (!first) return null;
  return !second || first.area > second.area * 2 ? first.el : null;
}

/** A video's title: its own label, the page's title if it is the main one, or a heading near it. */
export function titleOf(el: HTMLMediaElement, main: HTMLMediaElement | null): string | null {
  const own = ["data-title", "title", "aria-label"]
    .map((name) => usefulTitle(el.getAttribute(name)))
    .find((t) => t !== null);
  if (own) return own;
  if (el === main) return pageTitle(el.ownerDocument);
  // Look outwards, stopping before the box that also holds another video.
  for (let box = el.parentElement; box; box = box.parentElement) {
    if (box.querySelectorAll("video, audio").length > 1) return null;
    for (const heading of box.querySelectorAll(HEADINGS)) {
      const title = usefulTitle(heading.textContent);
      if (title) return title;
    }
  }
  return null;
}
