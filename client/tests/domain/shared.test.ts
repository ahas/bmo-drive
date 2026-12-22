import { afterAll, describe, expect, test } from "bun:test";

import type { FilePlaces } from "../../shared/types";

// What is shared with the owner (docs/files.md, "The Files screen"): each share a read-only place, read through
// the member's own roads. The relay's settings and the app's base path are the host's, stood in for here.
const host = { useAppConfig: () => ({ bmoUi: {} }), useRuntimeConfig: () => ({ app: { baseURL: "/" } }) };
const held = Object.fromEntries(Object.keys(host).map((name) => [name, Reflect.get(globalThis, name)]));

Object.assign(globalThis, host);
afterAll(() => {
  Object.assign(globalThis, held);
});

const { contentUrl, roadOf } = await import("../../app/domain/drive");

const places: FilePlaces = {
  viewer: "1",
  space: { place: "drive", usedBytes: null, quotaBytes: 0, error: null, errorCode: null },
  machines: [],
  shared: [
    { id: 4, place: "shared:4", owner: "3", name: "plans", kind: "folder" },
    { id: 2, place: "shared:2", owner: "9", name: "report.pdf", kind: "file" }
  ]
};

describe("what is shared with the owner", () => {
  test("is never written through", () => {
    expect(roadOf(places, "drive").writable).toBe(true);
    expect(roadOf(places, "shared:4").writable).toBe(false);
    expect(roadOf(places, "shared:2").writable).toBe(false);
  });

  test("is read by the member's own addresses", () => {
    expect(contentUrl(roadOf(places, "shared:4"), { place: "shared:4", path: "2025", name: "a b.txt" }, { download: true })).toBe("/drive/shared/4/content?download=true&path=2025%2Fa+b.txt");
    expect(contentUrl(roadOf(places, "shared:2"), { place: "shared:2", path: "", name: "report.pdf" }, { head: 16 })).toBe("/drive/shared/2/content?head=16");
  });
});
