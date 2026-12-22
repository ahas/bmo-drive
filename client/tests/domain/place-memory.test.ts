import { describe, expect, test } from "bun:test";

import { forgetPlace, rememberedPlace, rememberPlace, startingPlace } from "../../app/domain/place-memory";

import type { PlaceStore } from "../../app/domain/place-memory";
import type { FilePlaces } from "../../shared/types";

// Where the Files screen opens (docs/files.md, "The Files screen"): each viewer's own remembered folder, given up
// where its place is no longer theirs, and storage that refuses or holds nonsense remembering nothing.

class Store implements PlaceStore {
  kept = new Map<string, string>();
  getItem(key: string) {
    return this.kept.get(key) ?? null;
  }
  setItem(key: string, value: string) {
    this.kept.set(key, value);
  }
  removeItem(key: string) {
    this.kept.delete(key);
  }
}

const refused = () => {
  throw new Error("refused");
};
const refusing: PlaceStore = { getItem: refused, setItem: refused, removeItem: refused };

const member: FilePlaces = {
  viewer: "7",
  space: { place: "drive", usedBytes: null, quotaBytes: 0, error: null, errorCode: null },
  machines: [],
  shared: [{ id: 4, place: "shared:4", owner: "3", name: "plans", kind: "folder" }]
};
// This owner reaches this machine.
const machineHolder: FilePlaces = {
  ...member,
  viewer: "1",
  machines: [{ key: "local", name: "host", local: true, disks: [], garage: null, error: null }],
  shared: []
};

const inShare = { place: "shared:4", path: "2025" };
const onMachine = { place: "volume:/", path: "srv" };
const deep = { place: "drive", path: "photos/2024" };

describe("the folder the screen opens at", () => {
  test("is the address's, else the one the viewer last opened, each viewer's own", () => {
    const store = new Store();

    rememberPlace(store, "7", deep);
    rememberPlace(store, "1", onMachine);

    expect(startingPlace(inShare, rememberedPlace(store, "7"), member, "drive")).toEqual(inShare);
    expect(startingPlace(null, rememberedPlace(store, "7"), member, "drive")).toEqual(deep);
    expect(startingPlace(null, rememberedPlace(store, "1"), machineHolder, "volume:/")).toEqual(onMachine);
    expect(rememberedPlace(store, "9")).toBeNull();

    forgetPlace(store, "7");
    expect(rememberedPlace(store, "7")).toBeNull();
  });

  test("gives way to the first place where the viewer no longer reaches the remembered one", () => {
    const first = { place: "drive", path: "" };

    expect(startingPlace(null, onMachine, member, "drive")).toEqual(first);
    expect(startingPlace(null, inShare, member, "drive")).toEqual(inShare);
    expect(startingPlace(null, inShare, { ...member, shared: [] }, "drive")).toEqual(first);
    expect(startingPlace(null, inShare, machineHolder, "volume:/")).toEqual({ place: "volume:/", path: "" });
    expect(startingPlace(null, null, member, "drive")).toEqual(first);
  });

  test("is not remembered where the storage refuses or holds nonsense, and nothing fails", () => {
    const store = new Store();

    rememberPlace(refusing, "7", deep);
    forgetPlace(refusing, "7");
    expect(rememberedPlace(refusing, "7")).toBeNull();

    store.setItem("bmo-drive.files.place:8", "{not json");
    expect(rememberedPlace(store, "8")).toBeNull();
  });
});
