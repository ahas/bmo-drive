import { formatStamp } from "bmo-ui/app/domain/time";
import { findPlace, joinPath, parentPath, sharedItemOf } from "./files";

import type { FilePlaces } from "../../shared/types";
import type { FolderAt } from "./files";

// Entries on their way somewhere: what the clipboard holds, the path an entry is copied out as, and what a
// drop, a paste or the file chooser carries (docs/files.md).

// ---- The clipboard --------------------------------------------------------------------------------

/** What was cut or copied: entries of one place, and whether pasting moves them. */
export interface FilesClip {
  mode: "copy" | "cut";
  place: string;
  paths: string[];
}

/** Whether an entry is waiting, cut, to be moved — drawn dimmed until it is pasted. */
export function isCut(clip: FilesClip | null, at: FolderAt, name: string): boolean {
  return clip !== null && clip.mode === "cut" && clip.place === at.place && clip.paths.includes(joinPath(at.path, name));
}

/** Whether pasting the clip into a folder is a copy into the folder its entries came from. */
export function pastesBeside(clip: FilesClip, into: FolderAt): boolean {
  return clip.place === into.place && clip.paths.every((path) => (parentPath(path) ?? "") === into.path);
}

/** The path a place's entry is copied out as: the machine and mount it stands on, then the path. */
export function shownPath(places: FilePlaces | null, place: string, path: string): string {
  const share = sharedItemOf(places, place);

  // A shared file's place holds the file alone, under its own name; a shared folder's paths run from it.
  if (share !== null) return share.kind === "file" ? share.name : joinPath(share.name, path);

  const found = findPlace(places, place);
  const mount = found?.volume?.mount ?? "";
  const windows = /^[A-Za-z]:$/.test(mount);
  const joined = windows ? `${mount}\\${path.replaceAll("/", "\\")}` : mount === "" ? `/${path}` : `${mount.replace(/\/$/, "")}/${path}`;

  return found === null || found.machine.local ? joined : `${found.machine.name}:${joined}`;
}

// ---- Dropped files --------------------------------------------------------------------------------

/** One thing dropped from the desktop: a folder to make, or a file to upload, by its path inside the drop. */
export type Dropped = { kind: "folder"; path: string } | { kind: "file"; path: string; file: File };

// A dropped folder's entries, read the way the browser hands them: in batches until one comes empty.
function entriesOf(folder: FileSystemDirectoryEntry): Promise<FileSystemEntry[]> {
  const reader = folder.createReader();
  const all: FileSystemEntry[] = [];

  return new Promise((done, fail) => {
    const next = (): void =>
      reader.readEntries((batch) => {
        if (batch.length === 0) {
          done(all);
        } else {
          all.push(...batch);
          next();
        }
      }, fail);

    next();
  });
}

async function walkEntry(entry: FileSystemEntry, path: string, into: Dropped[]): Promise<void> {
  if (entry.isDirectory) {
    into.push({ kind: "folder", path });

    for (const inner of await entriesOf(entry as FileSystemDirectoryEntry)) {
      await walkEntry(inner, joinPath(path, inner.name), into);
    }
  } else if (entry.isFile) {
    const file = await new Promise<File>((done, fail) => (entry as FileSystemFileEntry).file(done, fail));

    into.push({ kind: "file", path, file });
  }
}

/** Everything a drop carries, each folder before what is in it, so making them in order makes the tree. */
export async function droppedItems(transfer: DataTransfer): Promise<Dropped[]> {
  const entries = [...transfer.items].map((item) => item.webkitGetAsEntry()).filter((one): one is FileSystemEntry => one !== null);

  if (entries.length === 0) {
    return [...transfer.files].map((file) => ({ kind: "file", path: file.name, file }));
  }

  const dropped: Dropped[] = [];

  for (const entry of entries) {
    await walkEntry(entry, entry.name, dropped);
  }

  return dropped;
}

// ---- Pasted files ---------------------------------------------------------------------------------

// How near the paste a file's time stands where the browser made the file at the paste.
const MADE_AT_PASTE_MS = 2_000;

/** Whether the browser made a pasted file at the paste, as it does a picture copied as a picture: under its
 * stock name or none, bearing the paste's own moment, where a file copied from a folder bears the time it was
 * last changed. */
function madeAtPaste(file: File, pastedAt: number): boolean {
  return file.name === "" || Math.abs(file.lastModified - pastedAt) < MADE_AT_PASTE_MS;
}

/** The name a picture the browser made at the paste takes: the moment of the paste, as the screen shows a time
 * but with dots for colons, which not every file system takes in a name, then the number of its place among such pictures of
 * the same paste after the first, then the ending the browser gave it. */
function pastedName(file: File, pastedAt: number, nth: number): string {
  const stamp = formatStamp(Math.floor(pastedAt / 1000)).replaceAll(":", ".");
  const numbered = nth > 1 ? `${stamp} (${nth})` : stamp;
  const dot = file.name.lastIndexOf(".");

  return dot > 0 ? `${numbered}${file.name.slice(dot)}` : numbered;
}

/** What a paste carries, each picture the browser made at the paste named for the paste's moment. */
export function namedPasted(items: Dropped[], pastedAt: number): Dropped[] {
  let nth = 0;

  return items.map((item) => {
    if (item.kind !== "file" || item.path.includes("/") || !madeAtPaste(item.file, pastedAt)) return item;

    nth += 1;

    return { ...item, path: pastedName(item.file, pastedAt, nth) };
  });
}

/** Whether a drag carries files from outside the page rather than entries of the list. */
export function carriesFiles(transfer: DataTransfer | null): boolean {
  return transfer !== null && [...transfer.types].includes("Files");
}

/** The drag type entries of the list travel under, inside the page. */
export const ENTRIES_DRAG = "application/x-drive-entries";

// ---- Picked files ---------------------------------------------------------------------------------

/** What the browser's own chooser handed over, as an upload takes it: each folder before what is in it. */
export function pickedItems(picked: readonly File[]): Dropped[] {
  const folders = new Set<string>();

  for (const file of picked) {
    const path = file.webkitRelativePath || file.name;
    const parts = path.split("/").slice(0, -1);

    parts.forEach((_, depth) => folders.add(parts.slice(0, depth + 1).join("/")));
  }

  return [
    ...[...folders].sort((one, other) => one.split("/").length - other.split("/").length).map((path): Dropped => ({ kind: "folder", path })),
    ...picked.map((file): Dropped => ({ kind: "file", path: file.webkitRelativePath || file.name, file }))
  ];
}
