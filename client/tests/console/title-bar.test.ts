import { describe, expect, test } from "bun:test";

// The Files screen's title bar (docs/files.md, 「The console plugin bundle」): the bundle's route asks for the
// console's bar, since a page's own meta call does nothing in the bundle build, and the page draws its own bar only
// where the console offers none.

const read = (path: string) => Bun.file(new URL(`../../${path}`, import.meta.url)).text();

describe("the Files screen's title bar", () => {
  test("the bundle's Files route asks for the console's title bar", async () => {
    expect(await read("console/routes.ts")).toContain('{ path: "/files", name: "files", meta: { consoleTitleBar: true }, component: FilesPage }');
  });

  test("the page draws its own bar only where the console offers none", async () => {
    const page = await read("app/pages/files/index.vue");

    expect(page).toContain('const consoleBar = inject<object | null>("bmo-console-title-bar", null);');
    expect(page).toContain('<UDashboardNavbar v-if="consoleBar === null"');
  });
});
