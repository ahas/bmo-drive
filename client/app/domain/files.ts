import { fileSizeText } from "./sizes";

import type { FileDrive, FileDriveKind, FileMachine, FilePlaces, FileSharedItem, FileSortKey, FileSpace, FileVolume } from "../../shared/types";
import type { Translate } from "bmo-ui/shared/wording";

// The Files screen's own reckoning: how the open folder is laid out and ordered, where a folder stands,
// and the machines and places the service reads (docs/files.md).

/** How many entries a page of the list carries; the tree asks for its folders a larger page at once. */
export const PAGE = 200;
export const TREE_PAGE = 1000;

/** How much of a text file the preview reads. */
export const TEXT_HEAD_BYTES = 1024 * 1024;

// ---- Views --------------------------------------------------------------------------------------

/** The ways the open folder is laid out, as a file explorer offers them. */
export const FILES_VIEWS = ["huge", "large", "medium", "small", "list", "details", "tiles", "content"] as const;

export type FilesView = (typeof FILES_VIEWS)[number];

export const DEFAULT_VIEW: FilesView = "details";

export const VIEW_ICONS: Record<FilesView, string> = {
  huge: "i-material-symbols-photo-size-select-large",
  large: "i-material-symbols-grid-view-outline",
  medium: "i-material-symbols-apps",
  small: "i-material-symbols-view-comfy-outline",
  list: "i-material-symbols-view-column-outline",
  details: "i-material-symbols-view-list-outline",
  tiles: "i-material-symbols-view-module-outline",
  content: "i-material-symbols-view-agenda-outline"
};

/** How large an entry's mark stands in each view, in pixels; a picture shows as itself from 48 up. */
export const VIEW_MARK: Record<FilesView, number> = {
  huge: 192,
  large: 96,
  medium: 48,
  small: 20,
  list: 20,
  details: 20,
  tiles: 48,
  content: 32
};

/** The language pack's name for each view, each key whole so it can be found by reading. */
export const VIEW_LABELS: Record<FilesView, string> = {
  huge: "drive.label.view_huge",
  large: "drive.label.view_large",
  medium: "drive.label.view_medium",
  small: "drive.label.view_small",
  list: "drive.label.view_list",
  details: "drive.label.view_details",
  tiles: "drive.label.view_tiles",
  content: "drive.label.view_content"
};

/** The language pack's name for each column a folder is sorted by. */
export const SORT_LABELS: Record<FileSortKey, string> = {
  name: "drive.label.name",
  modified: "drive.label.modified",
  size: "drive.label.size"
};

export function readView(value: unknown): FilesView {
  return (FILES_VIEWS as readonly unknown[]).includes(value) ? (value as FilesView) : DEFAULT_VIEW;
}

export interface FilesSort {
  by: FileSortKey;
  order: "asc" | "desc";
}

export const DEFAULT_SORT: FilesSort = { by: "name", order: "asc" };

// ---- Paths ----------------------------------------------------------------------------------------

/** A folder of one place: the place and the path under it, the empty path being its top. */
export interface FolderAt {
  place: string;
  path: string;
}

export function joinPath(path: string, name: string): string {
  return path === "" ? name : `${path}/${name}`;
}

/** The folder above a path, or null at the place's top. */
export function parentPath(path: string): string | null {
  if (path === "") {
    return null;
  }

  const cut = path.lastIndexOf("/");

  return cut < 0 ? "" : path.slice(0, cut);
}

export function lastName(path: string): string {
  return path.slice(path.lastIndexOf("/") + 1);
}

/** The path bar's steps: the place, then each folder down to the open one. */
export function crumbs(placeLabel: string, path: string): { label: string; path: string }[] {
  const names = path === "" ? [] : path.split("/");

  return [{ label: placeLabel, path: "" }, ...names.map((name, at) => ({ label: name, path: names.slice(0, at + 1).join("/") }))];
}

/** The order after a column's name is pressed: the same column turns round, another starts ascending. */
export function nextSort(sort: FilesSort, by: FileSortKey): FilesSort {
  return sort.by === by ? { by, order: sort.order === "asc" ? "desc" : "asc" } : { by, order: "asc" };
}

export function readSort(by: unknown, order: unknown): FilesSort {
  const key: FileSortKey = by === "size" || by === "modified" ? by : "name";

  return { by: key, order: order === "desc" ? "desc" : "asc" };
}

// ---- Machines and places --------------------------------------------------------------------------

const DRIVE_ICONS: Record<FileDriveKind, string> = {
  nvme: "i-material-symbols-hard-drive-2-outline",
  ssd: "i-material-symbols-hard-drive-2-outline",
  hdd: "i-material-symbols-hard-disk",
  usb: "i-material-symbols-usb",
  network: "i-material-symbols-cloud-outline",
  virtual: "i-material-symbols-storage"
};

export const GARAGE_ICON = "i-material-symbols-inventory-2-outline";

export const SPACE_ICON = "i-material-symbols-folder-special-outline";

export const SHARED_ICON = "i-material-symbols-folder-shared-outline";

/** The icon of the bookmarks' branch. */
export const BOOKMARKS_ICON = "i-material-symbols-bookmarks-outline";

// How the service names the place a share is walked as: a prefix, then the share's number.
const SHARED_PREFIX = "shared:";

/** The place a share with this number is walked as, named as the service names its entries. */
export function sharedPlace(id: number): string {
  return `${SHARED_PREFIX}${id}`;
}

/** Whether a place is named as a share's, whether or not that share still stands. */
export function isSharedPlace(place: string): boolean {
  return place.startsWith(SHARED_PREFIX);
}

/** The share a place is walked as, where it stands among those shared with the owner. */
export function sharedItemOf(places: FilePlaces | null, place: string): FileSharedItem | null {
  return places?.shared.find((one) => one.place === place) ?? null;
}

/** The name a sharer is shown by: the one the people directory answered, or the owner key as it stands. */
export function sharerName(names: ReadonlyMap<string, string>, owner: string): string {
  return names.get(owner) ?? owner;
}

/** Whether a place is the signed-in owner's drive. */
export function isSpace(places: FilePlaces | null, place: string): boolean {
  return places?.space?.place === place;
}

/** What the owner's drive holds, as its row says it: the usage beside its quota. */
export function spaceUsage(t: Translate, space: FileSpace): string | undefined {
  if (space.usedBytes === null) return undefined;

  const used = fileSizeText(space.usedBytes);

  return t("drive.label.space_usage", { used, quota: fileSizeText(space.quotaBytes) });
}

export function machineIcon(machine: FileMachine): string {
  return machine.local ? "i-material-symbols-computer-outline" : "i-material-symbols-dns-outline";
}

export function driveIcon(drive: FileDrive): string {
  return drive.kind === null ? "i-material-symbols-hard-drive-outline" : DRIVE_ICONS[drive.kind];
}

// How the service names a node's machine and every place on it: the node's name after a prefix, and a
// place's mount after that. Every other place is this machine's.
const NODE_PREFIX = "node:";

/** The key of the machine a place stands on: its node's, read off the place's own name, or this one's. */
export function machineKeyOf(place: string): string {
  if (!place.startsWith(NODE_PREFIX)) return "local";

  const rest = place.slice(NODE_PREFIX.length);
  const cut = rest.indexOf(":");

  return `${NODE_PREFIX}${cut < 0 ? rest : rest.slice(0, cut)}`;
}

/** Where a place stands among the machines read so far: its machine, and its drive and volume. */
interface PlaceFound {
  machine: FileMachine;
  drive: FileDrive | null;
  volume: FileVolume | null;
}

export function findPlace(places: FilePlaces | null, place: string): PlaceFound | null {
  for (const machine of places?.machines ?? []) {
    if (machine.garage?.place === place) return { machine, drive: null, volume: null };

    for (const drive of machine.disks ?? []) {
      const volume = drive.volumes.find((one) => one.place === place);

      if (volume !== undefined) return { machine, drive, volume };
    }
  }

  return null;
}

/**
 * A place's name where it stands at the head of the path bar: its drive's name, and the mount point
 * where the drive has several, after its machine's name where that is a node. Before the places are
 * read it is the mount point its own name carries.
 */
export function placeLabel(t: Translate, places: FilePlaces | null, place: string): string {
  if (isSpace(places, place)) return t("drive.label.space");

  const share = sharedItemOf(places, place);

  if (share !== null) return share.name;

  const found = findPlace(places, place);

  if (found === null) {
    const cut = place.lastIndexOf(":");

    return place === "garage" ? t("drive.label.garage") : cut < 0 ? place : place.slice(cut + 1) || place;
  }

  const { machine, drive, volume } = found;
  const own = drive === null || volume === null ? t("drive.label.garage") : drive.volumes.length > 1 ? `${drive.name} ${volume.mount}` : drive.name;

  return machine.local ? own : `${machine.name} · ${own}`;
}

/**
 * The first place to open where the address names none: this machine's root volume where the owner reaches
 * this machine, else its first volume, else its Garage, else the owner's drive.
 */
export function firstPlace(places: FilePlaces): string | null {
  const space = places.space?.error === null ? places.space.place : null;
  const here = places.machines.find((one) => one.local);
  const volumes = (here?.disks ?? []).flatMap((drive) => drive.volumes);

  return (volumes.find((one) => one.mount === "/") ?? volumes[0])?.place ?? here?.garage?.place ?? space;
}

/** The machines with one of them replaced by a fresh reading of it. */
export function withMachine(places: FilePlaces, read: FileMachine): FilePlaces {
  return { ...places, machines: places.machines.map((one) => (one.key === read.key ? read : one)) };
}
