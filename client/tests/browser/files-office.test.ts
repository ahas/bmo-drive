// Office files opened from the Files screen (docs/files.md, 「Office files」), driven in Chromium against stand-ins of
// the drive and of the artifact service, which stands the office engine, at a phone's width and a wide window: a file
// the engine reads offers its opening in the preview and opens on a screen of its own, which posts the session's
// token into its frame, never into an address, covers the frame until the engine's page says it stands, answers that
// page and keeps its row of back, name and download to one row's height; with no engine the file has no preview.

import { afterAll, beforeAll, expect, test } from "bun:test";

import words from "../../i18n/ko.json";
import { OFFICE_TOKEN, OFFICE_TOKEN_TTL, standBehind, standIn } from "../support/drive-stand-in";
import { standScreen } from "../support/screen";

import type { StandIn } from "../support/drive-stand-in";
import type { Screen } from "../support/screen";
import type { BrowserContext, BrowserContextOptions, Page } from "playwright-core";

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

const PHONE = { viewport: { width: 360, height: 780 }, hasTouch: true, isMobile: true };
const WIDE = { viewport: { width: 1280, height: 900 } };
const PLAN = "A rather long quarter plan name for the narrow screen.docx";

// The engine's page as the stand-in answers it: it says its frame stands, and writes down the screen's answer.
const ENGINE_PAGE = `<!doctype html><html><body><p>editor</p><script>
window.addEventListener("message", (event) => {
  if (JSON.parse(event.data).MessageId === "Host_PostmessageReady") document.title = "heard";
});
parent.postMessage(JSON.stringify({ MessageId: "App_LoadingStatus", Values: { Status: "Frame_Ready" } }), "*");
</script></body></html>`;

// What the artifact service was asked: each page of another host's file, and what the engine's page was posted.
interface Engine {
  formats: { edit: string[]; view: string[] };
  hosted: unknown[];
  posted: { address: string; body: string }[];
}

async function standEngine(context: BrowserContext, engine: Engine): Promise<void> {
  await context.route(
    (url) => url.pathname.startsWith("/artifact/"),
    async (route) => {
      const request = route.request();
      const path = new URL(request.url()).pathname.slice("/artifact".length);
      const json = (body: unknown) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(body) });

      if (path === "/office/formats") return json(engine.formats);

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
}

// The folder `docs` holding `readme.txt` and the office file.
function drive(): StandIn {
  const state = standIn();

  state.uploads.push({ folder: "docs", name: PLAN, conflict: null, bytes: 2_048 });

  return state;
}

async function driven(
  state: StandIn,
  options: BrowserContextOptions,
  run: (page: Page, engine: Engine) => Promise<void>,
  offered: Engine["formats"] = { edit: ["docx"], view: [] }
): Promise<void> {
  const context = await screen.browser.newContext(options);
  const engine: Engine = { formats: offered, hosted: [], posted: [] };

  context.setDefaultTimeout(STEP_MS);

  try {
    await standBehind(context, state);
    await standEngine(context, engine);
    await run(await context.newPage(), engine);
    expect(state.unanswered).toEqual([]);
  } finally {
    await context.close();
  }
}

async function heard(page: Page): Promise<void> {
  await page.waitForFunction(() => document.querySelector<HTMLIFrameElement>("[data-office-frame]")?.contentDocument?.title === "heard");
  // The skeleton has given way to the engine's page.
  await page.locator("[data-office-frame] ~ div").waitFor({ state: "detached" });
}

function officeAt(url: URL, path: string): boolean {
  return url.pathname === "/files/office" && url.searchParams.get("path") === path;
}

test("on a phone, the preview's open button leads to the file's screen, which posts the token into its frame and goes back", async () => {
  const state = drive();

  await driven(state, PHONE, async (page, engine) => {
    await page.goto(`${screen.origin}/files?place=drive&path=docs`);
    await page.locator(`[data-entry="${PLAN}"]`).first().tap();

    const open = page.locator("[data-office-open]");

    await open.waitFor();
    expect(await page.getByText(words.drive.status.no_preview).count()).toBe(0);
    await open.tap();
    await page.waitForURL((url) => officeAt(url, `docs/${PLAN}`));
    await heard(page);

    expect(state.offices).toEqual([{ route: `places/drive/entries/docs/${PLAN}/office`, body: {} }]);
    expect(engine.hosted).toEqual([{ source: "http://drive.invalid/wopi/files/f", name: PLAN, language: "ko" }]);
    expect(engine.posted).toHaveLength(1);
    expect(engine.posted[0]?.address).not.toContain(OFFICE_TOKEN);
    expect(page.url()).not.toContain(OFFICE_TOKEN);
    expect(new URLSearchParams(engine.posted[0]?.body).get("access_token")).toBe(OFFICE_TOKEN);
    expect(new URLSearchParams(engine.posted[0]?.body).get("access_token_ttl")).toBe(String(OFFICE_TOKEN_TTL));
    expect(await page.locator("[data-office-read-only]").count()).toBe(0);

    const measured = await page.evaluate(() => {
      const box = (selector: string) => document.querySelector(selector)!.getBoundingClientRect();
      const row = document.querySelector("[data-office-row]") as HTMLElement;
      const name = document.querySelector("[data-office-name]") as HTMLElement;

      return {
        rowHeight: box("[data-office-row]").height,
        rowOverflows: row.scrollWidth > row.clientWidth,
        nameText: name.textContent?.trim(),
        nameCut: name.scrollWidth > name.clientWidth,
        frameWidth: box("[data-office-frame]").width,
        under: box("[data-office-frame]").top - box("[data-office-row]").bottom,
        below: window.innerHeight - box("[data-office-frame]").bottom,
        width: window.innerWidth
      };
    });

    expect(measured.rowHeight).toBeLessThanOrEqual(56);
    expect(measured.rowOverflows).toBe(false);
    expect(measured.nameText).toBe(PLAN);
    expect(measured.nameCut).toBe(true);
    expect(measured.frameWidth).toBe(measured.width);
    expect(measured.under).toBeGreaterThanOrEqual(0);
    expect(Math.abs(measured.below)).toBeLessThanOrEqual(1);

    const download = page.locator("[data-office-row] a[download]");

    expect(await download.getAttribute("aria-label")).toBe(words.drive.action.download);
    expect(await download.getAttribute("href")).toContain("/content?download=true");

    await page.locator("[data-back]").tap();
    await page.waitForURL((url) => url.pathname === "/files" && url.searchParams.get("file") === PLAN);
    await page.locator(`[data-entry="${PLAN}"]`).first().waitFor();
    expect(await page.getByRole("dialog").count()).toBe(0);
  });
}, DRIVING_MS);

test("on a wide window, the menu's open and a double press open the file's screen, and a text file still previews", async () => {
  await driven(drive(), WIDE, async (page) => {
    await page.goto(`${screen.origin}/files?place=drive&path=docs`);
    await page.locator('[data-entry="readme.txt"]').first().click();
    await page.getByText("readme", { exact: true }).waitFor();

    const plan = page.locator(`[data-entry="${PLAN}"]`).first();

    await plan.click({ button: "right" });
    await page.getByRole("menuitem", { name: words.drive.action.open, exact: true }).click();
    await page.waitForURL((url) => officeAt(url, `docs/${PLAN}`));
    await heard(page);

    await page.goBack();
    await plan.dblclick();
    await page.waitForURL((url) => officeAt(url, `docs/${PLAN}`));
    await heard(page);
  });
}, DRIVING_MS);

test("a file shared with the owner opens read only, at its share's own session, and goes back to the share", async () => {
  const state = drive();

  state.shared.push({ id: 5, kind: "file", name: "memo.docx", ownerKey: "owner-b", permission: "read", sharedAt: 1_790_000_000_000 });

  await driven(state, WIDE, async (page) => {
    await page.goto(`${screen.origin}/files/office?${new URLSearchParams({ place: "shared:5", path: "memo.docx" })}`);
    await heard(page);
    await page.locator("[data-office-read-only]").waitFor();
    expect(state.offices).toEqual([{ route: "shared/5/office", body: { path: "" } }]);

    await page.locator("[data-back]").click();
    await page.waitForURL((url) => url.pathname === "/files" && url.searchParams.get("place") === "shared:5" && url.searchParams.get("file") === "memo.docx");
  });
}, DRIVING_MS);

test("with no engine, an office file has no preview and offers no opening", async () => {
  await driven(
    drive(),
    WIDE,
    async (page) => {
      await page.goto(`${screen.origin}/files?place=drive&path=docs`);
      await page.locator(`[data-entry="${PLAN}"]`).first().click();
      await page.getByText(words.drive.status.no_preview).waitFor();
      expect(await page.locator("[data-office-open]").count()).toBe(0);
    },
    { edit: [], view: [] }
  );
}, DRIVING_MS);
