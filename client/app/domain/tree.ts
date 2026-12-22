import { fileIcon, folderIcon } from "bmo-ui/app/domain/file-icons";
import { countText } from "bmo-ui/app/domain/numbers";
import { faultText } from "./refusals";
import { BOOKMARKS_ICON, GARAGE_ICON, SHARED_ICON, SPACE_ICON, driveIcon, findPlace, isSpace, joinPath, machineIcon, machineKeyOf, parentPath, sharedItemOf, spaceUsage } from "./files";
import { shownPath } from "./transfers";

import type { FileBookmark, FileDrive, FileMachine, FilePlaces, FileSharedItem, FileSpace } from "../../shared/types";
import type { FolderAt } from "./files";
import type { Translate } from "bmo-ui/shared/wording";

// The folder tree's rows out of the places and bookmarks the service reads: the owner's drive, the
// bookmarks, what is shared with the owner, then the machines, each with its drives (docs/files.md).

// ---- The tree -----------------------------------------------------------------------------------

/** One row of the folder tree, as Nuxt UI's tree takes it. */
export interface FilesTreeItem {
  // `machine:<key>` for a machine, `drive:<machine>\t<drive>` for a drive with several volumes,
  // `bookmarks` for the branch of the bookmarks and `bookmark:<id>` for one of them, `shared` for the branch
  // of what is shared with the owner, `<place>\n<path>` for a folder of a place.
  value: string;
  label: string;
  // What stands after the name: a mount point, where Garage stands, who shared it, why it cannot be opened.
  note?: string;
  failed?: boolean;
  // A row saying there is nothing to show, drawn quieter than the rows it stands among.
  muted?: boolean;
  // A row of a place nothing may be written to: nothing is dropped on it and its menu offers no change.
  readOnly?: boolean;
  icon: string;
  // The folder the row opens, where it opens one.
  folder?: FolderAt;
  // The machine the row is, where it is one.
  machine?: string;
  // The bookmark the row is, where it is one.
  bookmark?: FileBookmark;
  disabled?: boolean;
  // A row standing in for what is still being read.
  loading?: boolean;
  children?: FilesTreeItem[];
}

export function folderKey(at: FolderAt): string {
  return `${at.place}\n${at.path}`;
}

export function machineRowKey(key: string): string {
  return `machine:${key}`;
}

/** The key of the branch of the bookmarks. */
export const BOOKMARKS_ROW = "bookmarks";

/** The key of the branch of what is shared with the owner. */
export const SHARED_ROW = "shared";

function driveRowKey(machine: string, drive: string): string {
  return `drive:${machine}\t${drive}`;
}

/** What the tree knows of one folder's own folders. */
export type FolderChildren = { state: "loading" } | { state: "failed"; reason: string } | { state: "read"; names: string[]; more: number };

// What every row of the tree is drawn with: what is known of each folder, how a row of folders past the
// tree's page is said, and the name each sharer is shown by, once it is known.
interface TreeContext {
  known: ReadonlyMap<string, FolderChildren>;
  more: (count: number) => string;
  sharer: (owner: string) => string | undefined;
}

function loadingRow(key: string): FilesTreeItem {
  return { value: `${key}\n…`, label: "", icon: "", loading: true, disabled: true };
}

function failedRow(key: string, reason: string): FilesTreeItem {
  return { value: `${key}\n!`, label: reason, icon: "i-material-symbols-error-outline", failed: true, disabled: true };
}

function folderItem(at: FolderAt, label: string, icon: string, context: TreeContext, note?: string, readOnly = false): FilesTreeItem {
  const key = folderKey(at);
  const children = context.known.get(key);
  const item: FilesTreeItem = { value: key, label, icon, folder: at, ...(note === undefined ? {} : { note }), ...(readOnly ? { readOnly } : {}) };

  if (children === undefined || children.state === "loading") {
    // A folder not read yet still opens: its row carries the place its folders will stand in.
    return { ...item, children: [loadingRow(key)] };
  }

  if (children.state === "failed") {
    return { ...item, children: [failedRow(key, children.reason)] };
  }

  const inner = children.names.map((name) => folderItem({ place: at.place, path: joinPath(at.path, name) }, name, "", context, undefined, readOnly));

  if (children.more > 0) {
    inner.push({ value: `${key}\n+`, label: context.more(children.more), icon: "i-material-symbols-more-horiz", disabled: true });
  }

  return inner.length === 0 ? item : { ...item, children: inner };
}

function driveItems(t: Translate, machine: FileMachine, drives: readonly FileDrive[], context: TreeContext): FilesTreeItem[] {
  const items = drives.map((drive): FilesTreeItem => {
    const icon = driveIcon(drive);
    const [only] = drive.volumes;

    if (drive.volumes.length === 0) {
      return { value: driveRowKey(machine.key, drive.key), label: drive.name, note: t("drive.label.not_mounted"), icon, disabled: true };
    }

    if (drive.volumes.length === 1 && only !== undefined) {
      return folderItem({ place: only.place, path: "" }, drive.name, icon, context, only.mount);
    }

    return {
      value: driveRowKey(machine.key, drive.key),
      label: drive.name,
      icon,
      children: drive.volumes.map((volume) => folderItem({ place: volume.place, path: "" }, volume.mount, icon, context))
    };
  });

  const garage = machine.garage;

  if (garage === null) {
    return items;
  }

  // The drive Garage is installed on, as its row says it.
  const where = machine.disks?.find((one) => one.key === garage.disk)?.name;

  if (garage.error !== null) {
    return [...items, { value: folderKey({ place: garage.place, path: "" }), label: t("drive.label.garage"), note: faultText(t, garage.errorCode, garage.error), failed: true, icon: GARAGE_ICON, disabled: true }];
  }

  return [...items, folderItem({ place: garage.place, path: "" }, t("drive.label.garage"), GARAGE_ICON, context, where || undefined)];
}

/** The owner's drive as the tree's first row, its usage beside its name. */
function spaceItem(t: Translate, space: FileSpace, context: TreeContext): FilesTreeItem {
  const at = { place: space.place, path: "" };

  if (space.error !== null) {
    return { value: folderKey(at), label: t("drive.label.space"), note: faultText(t, space.errorCode, space.error), failed: true, icon: SPACE_ICON, disabled: true };
  }

  return folderItem(at, t("drive.label.space"), SPACE_ICON, context, spaceUsage(t, space));
}

/**
 * The bookmarks as one branch, each a row that unfolds to nothing and takes no drop, named by its entry with
 * the folder it stands in beside it. It waits while the bookmarks are unread, says why where they could not be
 * read, and says there is none where there is none.
 */
function bookmarksBranch(t: Translate, places: FilePlaces, bookmarks: readonly FileBookmark[] | null, failure: string | null): FilesTreeItem {
  const branch: FilesTreeItem = { value: BOOKMARKS_ROW, label: t("drive.label.bookmarks"), icon: BOOKMARKS_ICON };

  if (failure !== null) return { ...branch, children: [failedRow(BOOKMARKS_ROW, failure)] };
  if (bookmarks === null) return { ...branch, children: [loadingRow(BOOKMARKS_ROW)] };

  const children = bookmarks.map((bookmark): FilesTreeItem => ({
    // Not the folder's own key: the folder stands in the tree too, and each row's key is its alone.
    value: `bookmark:${bookmark.id}`,
    label: bookmark.name,
    note: shownPath(places, bookmark.place, parentPath(bookmark.path) ?? ""),
    icon: bookmark.kind === "folder" ? folderIcon(bookmark.name, false) : fileIcon(bookmark.name),
    bookmark
  }));
  const none: FilesTreeItem = { value: `${BOOKMARKS_ROW}\n-`, label: t("drive.label.no_bookmarks"), icon: "i-material-symbols-info-outline", muted: true, disabled: true };

  return { ...branch, children: children.length === 0 ? [none] : children };
}

/**
 * What is shared with the owner, as one branch: each share a read-only place named by its sharer, a folder
 * opening onto its own folders and a file standing alone; a row saying none is shared where none is.
 */
function sharedBranch(t: Translate, shared: readonly FileSharedItem[], context: TreeContext): FilesTreeItem {
  const children = shared.map((share): FilesTreeItem => {
    const at = { place: share.place, path: "" };
    const sharer = context.sharer(share.owner);

    return share.kind === "folder"
      ? folderItem(at, share.name, "", context, sharer, true)
      : { value: folderKey(at), label: share.name, ...(sharer === undefined ? {} : { note: sharer }), icon: fileIcon(share.name), folder: at, readOnly: true };
  });
  const none: FilesTreeItem = { value: `${SHARED_ROW}\n-`, label: t("drive.label.no_shared"), icon: "i-material-symbols-info-outline", muted: true, disabled: true };

  return { value: SHARED_ROW, label: t("drive.label.shared"), icon: SHARED_ICON, children: children.length === 0 ? [none] : children };
}

/**
 * The tree: the owner's drive, then the bookmarks, then what is shared with the owner, then each machine —
 * this one first — opening onto its drives and their volumes, and Garage. `sharers` holds the name each
 * sharer's owner key is shown by; a sharer not named yet stands with no name rather than a key the name then
 * replaces. `bookmarks` is null until they are read, and `bookmarksFailure` says why they could not be.
 */
export function filesTree(
  t: Translate,
  places: FilePlaces,
  known: ReadonlyMap<string, FolderChildren>,
  sharers: ReadonlyMap<string, string> = new Map(),
  bookmarks: readonly FileBookmark[] | null = null,
  bookmarksFailure: string | null = null
): FilesTreeItem[] {
  const context: TreeContext = { known, more: (count) => t("drive.label.more_folders", { n: countText(count) }), sharer: (owner) => sharers.get(owner) };
  const space = places.space === null ? [] : [spaceItem(t, places.space, context)];

  return [...space, bookmarksBranch(t, places, bookmarks, bookmarksFailure), sharedBranch(t, places.shared, context), ...machineItems(t, places, context)];
}

function machineItems(t: Translate, places: FilePlaces, context: TreeContext): FilesTreeItem[] {
  return places.machines.map((machine): FilesTreeItem => {
    const key = machineRowKey(machine.key);
    const item: FilesTreeItem = { value: key, label: machine.name, icon: machineIcon(machine), machine: machine.key };

    if (machine.disks === null) {
      // A machine not read yet still opens: its drives are read as it is unfolded.
      return { ...item, children: [machine.error === null ? loadingRow(key) : failedRow(key, faultText(t, machine.errorCode ?? null, machine.error))] };
    }

    const drives = driveItems(t, machine, machine.disks, context);

    return drives.length === 0 ? { ...item, note: t("drive.label.no_drives") } : { ...item, children: drives };
  });
}

/** Every row key from a machine, the owner's drive or the shared branch down to a folder, which the tree unfolds to show it. */
export function keysTo(places: FilePlaces, at: FolderAt): string[] {
  const found = findPlace(places, at.place);
  const machine = found?.machine.key ?? machineKeyOf(at.place);
  const names = at.path === "" ? [] : at.path.split("/");
  const own = names.slice(0, -1).map((_, depth) => folderKey({ place: at.place, path: names.slice(0, depth + 1).join("/") }));
  const drive = found?.drive;

  const top = at.path === "" ? [] : [folderKey({ place: at.place, path: "" })];

  if (isSpace(places, at.place)) return [...top, ...own];
  if (sharedItemOf(places, at.place) !== null) return [SHARED_ROW, ...top, ...own];

  return [
    machineRowKey(machine),
    ...(drive !== null && drive !== undefined && drive.volumes.length > 1 ? [driveRowKey(machine, drive.key)] : []),
    ...top,
    ...own
  ];
}
