import { afterAll, expect, test } from "bun:test";

import { namedPasted } from "../../app/domain/transfers";

import type { Dropped } from "../../app/domain/transfers";

// The names what is pasted is written under (docs/files.md, "The Files screen"). The time zone a name's moment is
// read in is the host's setting, stood in for here.
const held = Reflect.get(globalThis, "useAppConfig");

Object.assign(globalThis, { useAppConfig: () => ({ bmoUi: {} }) });
afterAll(() => {
  Object.assign(globalThis, { useAppConfig: held });
});

test("a picture the browser made at the paste takes the paste's moment, and any other file keeps its name", () => {
  const pastedAt = Date.UTC(2026, 10, 1, 9);
  const file = (path: string, lastModified: number): Dropped => ({ kind: "file", path, file: new File(["x"], path, { lastModified }) });
  const copied = [file("photo.png", pastedAt - 60_000), file("album/image.png", pastedAt)];

  const [first, second, ...kept] = namedPasted([file("image.png", pastedAt), file("image.png", pastedAt), ...copied], pastedAt);
  const stamp = first!.path.slice(0, -".png".length);

  expect(stamp).toMatch(/^\d{4}-\d{2}-\d{2} \d{2}\.\d{2}\.\d{2}$/);
  expect([first!.path, second!.path]).toEqual([`${stamp}.png`, `${stamp} (2).png`]);
  expect(kept.map((one) => one.path)).toEqual(["photo.png", "album/image.png"]);
});
