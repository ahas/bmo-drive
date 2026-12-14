// The Files screen's tree (docs/files.md, 「The Files screen」), driven in Chromium against a stand-in of the service
// with two nodes: the tree unfolds down to a folder as it is opened, and a row the viewer folds after stays folded.
// The owner's bookmarks stand in it as rows that go to what they keep, made and ended from the menus.

import { afterAll, beforeAll, expect, test } from "bun:test";

import words from "../../i18n/ko.json";
import { standBehind, standIn } from "../support/drive-stand-in";
import { standScreen } from "../support/screen";

import type { components } from "../../shared/openapi";
import type { StandIn } from "../support/drive-stand-in";
import type { Screen } from "../support/screen";
import type { Page } from "playwright-core";

let screen: Screen;

// What a test may take at most, a bound and never a wait: the dev server builds the screen on its first page.
const STANDING_MS = 300_000;
const DRIVING_MS = 120_000;

beforeAll(async () => {
  screen = await standScreen();
}, STANDING_MS);

afterAll(async () => {
  await screen?.close();
});

const ALPHA = "machine:node:alpha";
const BETA = "machine:node:beta";
// The drive row of `alpha`'s two volumes, which the screen knows only once that node's drives are read.
const ALPHA_DRIVE = "drive:node:alpha\tdisk";
const DEEP = "node:alpha:/\nprojects/deep";

// A row of the tree by its key, the control characters in it escaped as a CSS string takes them.
function row(page: Page, key: string) {
  return page.locator(`[data-row="${key.replace(/[\t\n]/g, (one) => `\\${one.charCodeAt(0).toString(16)} `)}"]`);
}

const DEEP_ADDRESS: Record<string, string> = { place: "node:alpha:/", path: "projects/deep" };

// The screen opened by an address, into `alpha`'s folder `projects/deep` where none is given.
async function opened(state: StandIn, run: (page: Page) => Promise<void>, viewport = { width: 1280, height: 900 }, address = DEEP_ADDRESS): Promise<void> {
  const context = await screen.browser.newContext({ viewport });

  try {
    await standBehind(context, state);

    const page = await context.newPage();

    await page.goto(`${screen.origin}/files?${new URLSearchParams(address)}`);
    await run(page);
    expect(state.unanswered).toEqual([]);
  } finally {
    await context.close();
  }
}

test("an address into a node not read yet unfolds the whole way down once its drives are read", async () => {
  await opened(standIn({ nodes: true }), async (page) => {
    await row(page, DEEP).waitFor();
    expect(await row(page, ALPHA_DRIVE).count()).toBe(1);
  });
}, DRIVING_MS);

test("a node folded stays folded as another is unfolded, and a folder opened anew unfolds the tree to it", async () => {
  await opened(standIn({ nodes: true }), async (page) => {
    await row(page, DEEP).waitFor();
    await row(page, ALPHA).click();
    await row(page, DEEP).waitFor({ state: "detached" });

    await row(page, BETA).click();
    await row(page, "node:beta:/\n").waitFor();
    expect(await row(page, ALPHA_DRIVE).count()).toBe(0);

    await page.locator('[data-entry="end"]').first().dblclick();
    await row(page, `${DEEP}/end`).waitFor();
  });
}, DRIVING_MS);

test("a node folded stays folded as the screen is read again", async () => {
  await opened(standIn({ nodes: true }), async (page) => {
    await row(page, DEEP).waitFor();
    await row(page, ALPHA).click();
    await row(page, DEEP).waitFor({ state: "detached" });

    const refresh = `button[aria-label="${words.drive.action.refresh}"]`;
    const read = page.waitForResponse((response) => response.url().includes("/drive/machine?nodeName=alpha"));

    await page.locator(refresh).click();
    await read;
    await page.waitForFunction((found) => document.querySelector<HTMLButtonElement>(found)?.disabled === false, refresh);
    expect(await row(page, ALPHA_DRIVE).count()).toBe(0);
  });
}, DRIVING_MS);

test("a node folded while its drives are still being read stays folded once they are", async () => {
  const state = standIn({ nodes: true });
  const gate = Promise.withResolvers<void>();

  state.held = gate.promise;

  await opened(state, async (page) => {
    await row(page, ALPHA).click();

    const read = page.waitForResponse((response) => response.url().includes("/drive/machine?nodeName=alpha"));

    gate.resolve();
    await read;
    await row(page, BETA).click();
    await row(page, "node:beta:/\n").waitFor();
    expect(await row(page, ALPHA_DRIVE).count()).toBe(0);
  });
}, DRIVING_MS);

test("on a phone, a node folded in the tree's drawer stays folded as the drawer is opened again", async () => {
  await opened(standIn({ nodes: true }), async (page) => {
    const drawer = page.getByRole("dialog");
    const tree = `button[aria-label="${words.drive.action.tree}"]`;

    await page.locator('[data-entry="end"]').first().waitFor();
    await page.locator(tree).click();
    await row(page, DEEP).waitFor();
    await row(page, ALPHA).click();
    await row(page, DEEP).waitFor({ state: "detached" });
    await row(page, BETA).click();
    await row(page, "node:beta:/\n").waitFor();

    await page.keyboard.press("Escape");
    await drawer.waitFor({ state: "detached" });
    await page.locator(tree).click();
    await row(page, BETA).waitFor();
    expect(await row(page, ALPHA_DRIVE).count()).toBe(0);
  }, { width: 360, height: 780 });
}, DRIVING_MS);

const TOP = { place: "drive" };
const DOCS = { place: "drive", path: "docs" };
const WIDE = { width: 1280, height: 900 };
const PHONE = { width: 360, height: 780 };

function mark(id: number, path: string, kind: components["schemas"]["ShareKind"]): components["schemas"]["Bookmark"] {
  return { id, placeName: "drive", path, name: path.slice(path.lastIndexOf("/") + 1), kind, createdAt: 0 };
}

// The stand-in holding a bookmark of the folder `docs`, of the text in it and of a picture uploaded into it.
function bookmarked(): StandIn {
  const state = standIn();

  state.uploads.push({ folder: "docs", name: "photo.png", conflict: null, bytes: 1 });
  state.bookmarks.push(mark(3, "docs", "folder"), mark(2, "docs/readme.txt", "file"), mark(1, "docs/photo.png", "file"));

  return state;
}

// Whether the address names these parts and no others of a folder's.
function at(page: Page, path: string | null, file: string | null): Promise<void> {
  return page.waitForURL((url) => url.searchParams.get("path") === path && url.searchParams.get("file") === file);
}

function item(page: Page, name: string) {
  return page.getByRole("menuitem", { name, exact: true });
}

// The list's foot once one of its two entries is the chosen one.
function chosenFoot(page: Page, name: string) {
  return page.getByText(words.drive.label.chosen.replace("{n}", "2").replace("{name}", name), { exact: true });
}

test("a folder's bookmark opens the folder, a file's opens its folder with the file chosen, and a refresh reads them again", async () => {
  const state = bookmarked();

  await opened(state, async (page) => {
    await row(page, "bookmark:2").click();
    await at(page, "docs", "readme.txt");
    await chosenFoot(page, "readme.txt").waitFor();

    await row(page, "bookmark:1").click();
    await at(page, "docs", "photo.png");
    await chosenFoot(page, "photo.png").waitFor();

    await row(page, "bookmark:3").click();
    await at(page, "docs", null);

    state.bookmarks.unshift(mark(4, "docs/later.txt", "file"));
    await page.locator(`button[aria-label="${words.drive.action.refresh}"]`).click();
    await row(page, "bookmark:4").waitFor();
  }, WIDE, TOP);
}, DRIVING_MS);

test("a bookmark's menu goes to it, opens a file as the list does and lets the bookmark go", async () => {
  const state = bookmarked();

  await opened(state, async (page) => {
    await row(page, "bookmark:3").click({ button: "right" });
    await item(page, words.drive.action.go_to_location).waitFor();
    expect(await item(page, words.drive.action.open).count()).toBe(0);
    await page.keyboard.press("Escape");
    await page.getByRole("menu").waitFor({ state: "detached" });

    await row(page, "bookmark:1").click({ button: "right" });
    await item(page, words.drive.action.open).click();
    await at(page, "docs", "photo.png");

    await page.getByRole("dialog").locator('img[src*="docs%2Fphoto.png"]').waitFor();
    await page.keyboard.press("Escape");
    await page.getByRole("dialog").waitFor({ state: "detached" });

    await row(page, "bookmark:2").click({ button: "right" });

    const tab = page.context().waitForEvent("page");

    await item(page, words.drive.action.open).click();
    await (await tab).waitForURL((url) => url.pathname.includes("readme.txt"));

    await row(page, "bookmark:2").click({ button: "right" });
    await item(page, words.drive.action.unbookmark).click();
    await row(page, "bookmark:2").waitFor({ state: "detached" });
    expect(state.bookmarks.map((one) => one.id)).toEqual([3, 1]);

    // One ended elsewhere since it was read is refused, and the bookmarks read again no longer hold it.
    state.bookmarks.shift();
    await row(page, "bookmark:3").click({ button: "right" });
    await item(page, words.drive.action.unbookmark).click();
    await page.getByText(words.drive.error["not-found"]).waitFor();
    await row(page, "bookmark:3").waitFor({ state: "detached" });
  }, WIDE, TOP);
}, DRIVING_MS);

test("an entry is bookmarked and let go from the list's menu and a folder's in the tree, and a shared one is offered neither", async () => {
  const state = standIn();

  state.shared.push({ id: 7, kind: "file", name: "plan.txt", ownerKey: "owner-b", permission: "read", sharedAt: 0 });

  await opened(state, async (page) => {
    const none = page.getByText(words.drive.label.no_bookmarks, { exact: true });
    const entry = page.locator('[data-entry="readme.txt"]').first();

    await none.waitFor();
    await entry.click({ button: "right" });
    await item(page, words.drive.action.bookmark).click();
    await row(page, "bookmark:1").waitFor();
    expect(state.bookmarks.map((one) => [one.placeName, one.path, one.kind])).toEqual([["drive", "docs/readme.txt", "file"]]);

    await page.getByRole("menu").waitFor({ state: "detached" });
    await entry.click({ button: "right" });
    await item(page, words.drive.action.unbookmark).click();
    await none.waitFor();
    expect(state.bookmarks).toEqual([]);

    await page.getByRole("menu").waitFor({ state: "detached" });
    await row(page, "drive\ndocs").click({ button: "right" });
    await item(page, words.drive.action.bookmark).click();
    await row(page, "bookmark:1").waitFor();
    expect(state.bookmarks.map((one) => [one.path, one.kind])).toEqual([["docs", "folder"]]);

    await page.getByRole("menu").waitFor({ state: "detached" });
    await row(page, "drive\ndocs").click({ button: "right" });
    await item(page, words.drive.action.unbookmark).waitFor();
    await page.keyboard.press("Escape");
    await page.getByRole("menu").waitFor({ state: "detached" });

    await row(page, "shared:7\n").click({ button: "right" });
    await item(page, words.drive.action.open).waitFor();
    expect(await item(page, words.drive.action.bookmark).count()).toBe(0);
  }, WIDE, DOCS);
}, DRIVING_MS);

test("on a phone, a bookmark pressed or opened in the tree's drawer closes it and stays where it went", async () => {
  await opened(bookmarked(), async (page) => {
    const tree = `button[aria-label="${words.drive.action.tree}"]`;

    await page.locator('[data-entry="docs"]').first().waitFor();
    await page.locator(tree).click();
    await row(page, "bookmark:2").click();
    await at(page, "docs", "readme.txt");
    await page.getByRole("dialog").waitFor({ state: "detached" });
    await chosenFoot(page, "readme.txt").waitFor();
    await at(page, "docs", "readme.txt");

    await page.locator(tree).click();
    await row(page, "bookmark:1").click({ button: "right" });
    await item(page, words.drive.action.open).click();

    await page.getByRole("dialog").locator('img[src*="docs%2Fphoto.png"]').waitFor();
    await at(page, "docs", "photo.png");
    expect(await page.getByRole("dialog").count()).toBe(1);
  }, PHONE, TOP);
}, DRIVING_MS);
