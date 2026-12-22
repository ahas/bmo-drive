// The Files screen's flows that save, share and open (docs/files.md, 「The Files screen」 and 「Office files」), driven
// in Chromium at a wide window against stand-ins of the drive and of the artifact service, which stands the office
// engine: files dropped or pasted are written into the open folder, a paste into a field stays the field's text,
// entries copied on the screen are pasted, entries are bookmarked and let go, an office file opens with its session's
// token posted into its frame and never in an address, and a file shared with the owner opens read only.

import { afterAll, beforeAll, expect, test } from "bun:test";

import words from "../../i18n/ko.json";
import { OFFICE_TOKEN, OFFICE_TOKEN_TTL, standBehind, standIn } from "../support/drive-stand-in";
import { standScreen } from "../support/screen";

import type { StandIn } from "../support/drive-stand-in";
import type { Screen } from "../support/screen";
import type { BrowserContext, Page } from "playwright-core";

let screen: Screen;

// What a test may take at most, a bound and never a wait: the dev server builds the screen on its first page.
const STANDING_MS = 300_000;
const DRIVING_MS = 120_000;
const STEP_MS = 40_000;

beforeAll(async () => {
  screen = await standScreen();
}, STANDING_MS);

afterAll(async () => {
  await screen?.close();
});

const PLAN = "quarter plan.docx";

// The engine's page as the stand-in answers it: it says its frame stands, and writes down the screen's answer.
const ENGINE_PAGE = `<!doctype html><html><body><p>editor</p><script>
window.addEventListener("message", (event) => {
  if (JSON.parse(event.data).MessageId === "Host_PostmessageReady") document.title = "heard";
});
parent.postMessage(JSON.stringify({ MessageId: "App_LoadingStatus", Values: { Status: "Frame_Ready" } }), "*");
</script></body></html>`;

// What the artifact service was asked: each page of another host's file, and what the engine's page was posted.
interface Engine {
  hosted: unknown[];
  posted: { address: string; body: string }[];
}

// The office engine standing for `.docx`, routed after the drive's stand-in, whose answer says no engine stands.
async function standEngine(context: BrowserContext): Promise<Engine> {
  const engine: Engine = { hosted: [], posted: [] };

  await context.route(
    (url) => url.pathname.startsWith("/artifact/"),
    async (route) => {
      const request = route.request();
      const path = new URL(request.url()).pathname.slice("/artifact".length);
      const json = (body: unknown) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(body) });

      if (path === "/office/formats") return json({ edit: ["docx"], view: [] });

      if (path === "/office/hosted") {
        engine.hosted.push(request.postDataJSON());

        return json({ action: `${screen.origin}/artifact/office/editor/browser/x/cool.html?WOPISrc=source`, edits: true });
      }

      if (path === "/office/editor/browser/x/cool.html") {
        engine.posted.push({ address: request.url(), body: request.postData() ?? "" });

        return route.fulfill({ status: 200, contentType: "text/html", body: ENGINE_PAGE });
      }

      return route.fulfill({ status: 404, body: "" });
    }
  );

  return engine;
}

// The screen's page in its own context, with the system clipboard the page's to read and write, handed to `drive`
// and closed however `drive` ends.
async function driven(state: StandIn, drive: (page: Page, engine: Engine) => Promise<void>): Promise<void> {
  const context = await screen.browser.newContext({ viewport: { width: 1400, height: 900 } });

  context.setDefaultTimeout(STEP_MS);

  try {
    await context.grantPermissions(["clipboard-read", "clipboard-write"], { origin: screen.origin });
    await standBehind(context, state);

    const engine = await standEngine(context);

    await drive(await context.newPage(), engine);
    expect(state.unanswered).toEqual([]);
  } finally {
    await context.close();
  }
}

// The screen opened at the folder `docs`.
async function onFolder(state: StandIn, drive: (page: Page) => Promise<void>): Promise<void> {
  await driven(state, async (page) => {
    await page.goto(`${screen.origin}/files?place=drive&path=docs`);
    await page.locator('[data-entry="readme.txt"]').first().waitFor();
    await drive(page);
  });
}

// Whether what is read comes to hold within the bound given.
async function until(holds: () => boolean | Promise<boolean>, ms = 15_000): Promise<boolean> {
  const end = Date.now() + ms;

  while (Date.now() < end) {
    if (await holds()) return true;

    await Bun.sleep(100);
  }

  return await holds();
}

// A picture put on the system clipboard as a screenshot tool puts one, with words beside it where they are given.
async function copyPicture(page: Page, text?: string): Promise<void> {
  await page.evaluate(async (beside) => {
    const canvas = document.createElement("canvas");

    canvas.width = 2;
    canvas.height = 2;

    const picture = await new Promise<Blob>((done) => canvas.toBlob((made) => done(made as Blob), "image/png"));
    const kinds: Record<string, Blob> = { "image/png": picture };

    if (beside !== undefined) kinds["text/plain"] = new Blob([beside], { type: "text/plain" });

    await navigator.clipboard.write([new ClipboardItem(kinds)]);
  }, text);
}

// Files copied in a file manager, pasted on the screen: a paste whose clipboard carries them, each bearing the time
// it was last changed, long before the paste.
async function pasteCopiedFiles(page: Page, files: Array<{ name: string; text: string }>): Promise<void> {
  await page.evaluate((copied) => {
    const transfer = new DataTransfer();

    for (const one of copied) transfer.items.add(new File([one.text], one.name, { type: "text/plain", lastModified: Date.UTC(2026, 0, 1) }));

    document.body.dispatchEvent(new ClipboardEvent("paste", { clipboardData: transfer, bubbles: true, cancelable: true }));
  }, files);
}

// A row of the tree by its key, the control characters in it escaped as a CSS string takes them.
function row(page: Page, key: string) {
  return page.locator(`[data-row="${key.replace(/[\t\n]/g, (one) => `\\${one.charCodeAt(0).toString(16)} `)}"]`);
}

function item(page: Page, name: string) {
  return page.getByRole("menuitem", { name, exact: true });
}

// The folder `docs` holding `readme.txt` and the office file.
function withOfficeFile(): StandIn {
  const state = standIn();

  state.uploads.push({ folder: "docs", name: PLAN, conflict: null, bytes: 2_048 });

  return state;
}

async function heard(page: Page): Promise<void> {
  await page.waitForFunction(() => document.querySelector<HTMLIFrameElement>("[data-office-frame]")?.contentDocument?.title === "heard");
}

test("files dropped on the open folder's list are written into it", async () => {
  const state = standIn();

  await onFolder(state, async (page) => {
    const list = page.locator('[data-entry="readme.txt"]').first();

    await list.evaluate((target) => {
      const transfer = new DataTransfer();

      transfer.items.add(new File(["first notes"], "notes.txt", { type: "text/plain" }));
      transfer.items.add(new File(["more"], "more.txt", { type: "text/plain" }));

      for (const kind of ["dragenter", "dragover", "drop"]) target.dispatchEvent(new DragEvent(kind, { dataTransfer: transfer, bubbles: true, cancelable: true }));
    });

    expect(await until(() => state.uploads.length === 2)).toBe(true);
    expect(state.uploads).toEqual([
      { folder: "docs", name: "notes.txt", conflict: "refuse", bytes: 11 },
      { folder: "docs", name: "more.txt", conflict: "refuse", bytes: 4 }
    ]);
    await page.locator('[data-entry="notes.txt"]').first().waitFor();
  });
}, DRIVING_MS);

test("files pasted are written into the open folder under their own names", async () => {
  const state = standIn();

  await onFolder(state, async (page) => {
    await pasteCopiedFiles(page, [{ name: "report.txt", text: "quarterly" }]);

    expect(await until(() => state.uploads.length === 1)).toBe(true);
    expect(state.uploads).toEqual([{ folder: "docs", name: "report.txt", conflict: "refuse", bytes: 9 }]);
  });
}, DRIVING_MS);

test("a paste into the rename field stays the field's text and uploads nothing", async () => {
  const state = standIn();

  await onFolder(state, async (page) => {
    await copyPicture(page, "renamed");
    await page.locator('[data-entry="readme.txt"]').first().click();
    await page.keyboard.press("F2");

    const field = page.locator('[data-entry="readme.txt"] input').first();

    await field.waitFor();
    await field.fill("");
    await page.keyboard.press("ControlOrMeta+V");
    expect(await until(async () => (await field.inputValue()) === "renamed")).toBe(true);
    await page.keyboard.press("Escape");

    // A paste the screen does read, after it: its upload arriving says every paste before it was read too.
    await pasteCopiedFiles(page, [{ name: "after.txt", text: "after" }]);
    expect(await until(() => state.uploads.length > 0)).toBe(true);
    expect(state.uploads.map((one) => one.name)).toEqual(["after.txt"]);
  });
}, DRIVING_MS);

test("a paste with no file in it pastes the entries copied on the screen, the newer copy over a picture copied before", async () => {
  const state = standIn();

  await onFolder(state, async (page) => {
    await copyPicture(page);
    await page.locator('[data-entry="readme.txt"]').first().click();
    await page.keyboard.press("ControlOrMeta+C");
    // The copy's paths reach the system clipboard on the browser's own time, as a person's next key never outruns.
    expect(await until(async () => (await page.evaluate(() => navigator.clipboard.readText())) !== "")).toBe(true);
    await page.keyboard.press("ControlOrMeta+V");

    expect(await until(() => state.copies.length === 1)).toBe(true);
    expect(state.copies).toEqual([{ paths: ["docs/readme.txt"], to: "docs" }]);
    expect(state.uploads).toEqual([]);
  });
}, DRIVING_MS);

test("an entry is bookmarked and let go from the list's menu and a folder's in the tree, and a shared one is offered neither", async () => {
  const state = standIn();

  state.shared.push({ id: 7, kind: "file", name: "plan.txt", ownerKey: "owner-b", permission: "read", sharedAt: 0 });

  await onFolder(state, async (page) => {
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
  });
}, DRIVING_MS);

test("an office file opens on its own screen, which posts the session's token into its frame and never into an address", async () => {
  const state = withOfficeFile();

  await driven(state, async (page, engine) => {
    await page.goto(`${screen.origin}/files?place=drive&path=docs`);
    await page.locator(`[data-entry="${PLAN}"]`).first().click();
    await page.locator("[data-office-open]").click();
    await page.waitForURL((url) => url.pathname === "/files/office" && url.searchParams.get("path") === `docs/${PLAN}`);
    await heard(page);

    expect(state.offices).toEqual([{ route: `places/drive/entries/docs/${PLAN}/office`, body: {} }]);
    expect(engine.hosted).toEqual([{ source: "http://drive.invalid/wopi/files/f", name: PLAN, language: "ko" }]);
    expect(engine.posted).toHaveLength(1);
    expect(engine.posted[0]?.address).not.toContain(OFFICE_TOKEN);
    expect(page.url()).not.toContain(OFFICE_TOKEN);
    expect(new URLSearchParams(engine.posted[0]?.body).get("access_token")).toBe(OFFICE_TOKEN);
    expect(new URLSearchParams(engine.posted[0]?.body).get("access_token_ttl")).toBe(String(OFFICE_TOKEN_TTL));
  });
}, DRIVING_MS);

test("a file shared with the owner opens read only, at its share's own session, and goes back to the share", async () => {
  const state = standIn();

  state.shared.push({ id: 5, kind: "file", name: "memo.docx", ownerKey: "owner-b", permission: "read", sharedAt: 1_790_000_000_000 });

  await driven(state, async (page) => {
    await page.goto(`${screen.origin}/files/office?${new URLSearchParams({ place: "shared:5", path: "memo.docx" })}`);
    await heard(page);
    await page.locator("[data-office-read-only]").waitFor();
    expect(state.offices).toEqual([{ route: "shared/5/office", body: { path: "" } }]);

    await page.locator("[data-back]").click();
    await page.waitForURL((url) => url.pathname === "/files" && url.searchParams.get("place") === "shared:5" && url.searchParams.get("file") === "memo.docx");
  });
}, DRIVING_MS);
