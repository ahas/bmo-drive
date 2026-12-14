// The Files screen's tree (docs/files.md, 「The Files screen」), driven in Chromium against a stand-in of the service
// with two nodes: the tree unfolds down to a folder as it is opened, and a row the viewer folds after stays folded.

import { afterAll, beforeAll, expect, test } from "bun:test";

import words from "../../i18n/ko.json";
import { standBehind, standIn } from "../support/drive-stand-in";
import { standScreen } from "../support/screen";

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

// The screen opened by an address into `alpha`'s folder `projects/deep`.
async function opened(state: StandIn, run: (page: Page) => Promise<void>, viewport = { width: 1280, height: 900 }): Promise<void> {
  const context = await screen.browser.newContext({ viewport });

  try {
    await standBehind(context, state);

    const page = await context.newPage();

    await page.goto(`${screen.origin}/files?${new URLSearchParams({ place: "node:alpha:/", path: "projects/deep" })}`);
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
