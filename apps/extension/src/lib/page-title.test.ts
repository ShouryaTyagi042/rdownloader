import { afterEach, describe, expect, it } from "vitest";

import { mainVideo, pageTitle, titleOf } from "./page-title";

function page(title: string, body: string, head = ""): HTMLMediaElement[] {
  document.head.innerHTML = `<title>${title}</title>${head}`;
  document.body.innerHTML = body;
  return [...document.querySelectorAll<HTMLMediaElement>("video")];
}

afterEach(() => {
  page("", "");
});

describe("page titles", () => {
  it("prefers the heading, which has no site name", () => {
    page("My film – SomeSite", "<h1>SomeOther</h1><h1> My\n film </h1>");
    expect(pageTitle(document)).toBe("My film");
  });

  it("ignores a logo heading and falls back to og:title, then the tab title", () => {
    const og = `<meta property="og:title" content="My film">`;
    page("Watch online", "<h1>Logo Inc</h1>", og);
    expect(pageTitle(document)).toBe("My film");
    page("My film | Site", "", `<meta property="og:site_name" content="Site">`);
    expect(pageTitle(document)).toBe("My film");
  });

  it("titles the only video after the page, unless it has its own label", () => {
    const [plain] = page("My film", "<video></video>");
    if (!plain) throw new Error("no video");
    expect(titleOf(plain, mainVideo([plain]))).toBe("My film");
    plain.title = "Trailer one";
    expect(titleOf(plain, plain)).toBe("Trailer one");
  });

  it("titles several videos after the heading next to each", () => {
    const videos = page(
      "Feed",
      `<h1>Feed</h1><article><h2>First clip</h2><video></video></article>
       <article><video></video><h2>Second clip</h2></article><div><video></video></div>`,
    );
    const main = mainVideo(videos);
    expect(main).toBeNull();
    expect(videos.map((v) => titleOf(v, main))).toEqual(["First clip", "Second clip", null]);
  });
});
