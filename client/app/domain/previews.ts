import { fileIcon, folderIcon } from "bmo-ui/app/domain/file-icons";
import { countText } from "bmo-ui/app/domain/numbers";
import { formatStamp } from "bmo-ui/app/domain/time";
import { fileSizeText } from "./sizes";

import type { FileEntry } from "../../shared/types";
import type { BarProperty } from "bmo-ui/app/domain/tabs";
import type { Translate } from "bmo-ui/shared/wording";

// What a file is, by its name and its bytes: what it is previewed as, the icon it stands with and the
// details its properties list (docs/files.md).

/** A picture at most this large stands as its own small version where its icon is large enough. */
const THUMBNAIL_MOST_BYTES = 8 * 1024 * 1024;

// ---- What a file is -------------------------------------------------------------------------------

const IMAGE_ENDS = new Set(["png", "jpg", "jpeg", "gif", "webp", "bmp", "avif", "ico", "svg"]);

// Endings tried in the browser's own player; one whose codec it cannot play says so when it is tried.
const VIDEO_ENDS = new Set(["mp4", "m4v", "webm", "mov", "mkv", "ogv", "avi", "3gp", "wmv", "flv", "mpg", "mpeg"]);

// Endings that are never text, so no head is asked of them.
const BINARY_ENDS = new Set([
  "zip", "gz", "tgz", "xz", "zst", "bz2", "7z", "rar", "tar", "iso", "img", "qcow2", "vmdk",
  "mp3", "wav", "ogg", "flac", "m4a", "aac", "opus",
  "exe", "dll", "so", "o", "a", "bin", "class", "jar", "wasm", "pyc",
  "db", "sqlite", "sqlite3", "lmdb", "mdb", "parquet", "arrow", "npy", "pt", "safetensors", "gguf", "onnx",
  "ttf", "otf", "woff", "woff2", "hwp", "psd"
]);

type PreviewKind = "image" | "pdf" | "video" | "text" | "none";

function endOf(name: string): string {
  const dot = name.lastIndexOf(".");

  return dot <= 0 ? "" : name.slice(dot + 1).toLowerCase();
}

/**
 * What a file is previewed as, by its name: a picture, a PDF, a video, or text — every name not known
 * to be something else is tried as text, and the head read decides (`textOf`).
 */
export function previewKind(name: string): PreviewKind {
  const end = endOf(name);

  if (IMAGE_ENDS.has(end)) return "image";
  if (end === "pdf") return "pdf";
  if (VIDEO_ENDS.has(end)) return "video";
  if (BINARY_ENDS.has(end)) return "none";

  return "text";
}

export function isJson(name: string): boolean {
  return ["json", "jsonc", "jsonl", "geojson", "webmanifest"].includes(endOf(name));
}

/** A head read as text, or null where it is not text: bytes that are not UTF-8, or a NUL among them. */
export function textOf(bytes: Uint8Array, cut: boolean): string | null {
  if (bytes.includes(0)) {
    return null;
  }

  try {
    // A head cut mid-character ends in a broken sequence; only the last few bytes may be one.
    return new TextDecoder("utf-8", { fatal: true }).decode(cut ? trimmedTail(bytes) : bytes);
  } catch {
    return null;
  }
}

// The bytes up to the start of a character the cut broke in two.
function trimmedTail(bytes: Uint8Array): Uint8Array {
  for (let back = 1; back <= Math.min(3, bytes.length); back++) {
    const byte = bytes[bytes.length - back]!;

    if ((byte & 0xc0) !== 0x80) {
      const width = byte >= 0xf0 ? 4 : byte >= 0xe0 ? 3 : byte >= 0xc0 ? 2 : 1;

      return width > back ? bytes.subarray(0, bytes.length - back) : bytes;
    }
  }

  return bytes;
}

/** A JSON file laid out with its indentation; text that is not JSON stands as it is. */
export function laidOutJson(text: string): string {
  try {
    return JSON.stringify(JSON.parse(text), null, 2);
  } catch {
    return text;
  }
}

/** A file's size as a file explorer's list writes it: in kilobytes, rounded up, with separators. */
export function listSize(bytes: number): string {
  return `${countText(Math.ceil(bytes / 1024))}KB`;
}

/** The type a file explorer names an entry by: a folder, a file of its ending, or a plain file. */
export function typeLabel(t: Translate, entry: FileEntry): string {
  if (entry.kind === "folder") return t("drive.label.folder");

  const dot = entry.name.lastIndexOf(".");

  return dot > 0 ? t("drive.label.file_type", { end: entry.name.slice(dot + 1).toUpperCase() }) : t("drive.label.plain_file");
}

/**
 * An entry's details as the properties viewer lists them: where it is, who shared it where it stands in a
 * share, what it is, how large, when changed.
 */
export function entryProperties(t: Translate, placeName: string, path: string, entry: FileEntry, sharer: string | null = null): BarProperty[] {
  return [
    { label: t("drive.label.place"), value: placeName },
    ...(sharer === null ? [] : [{ label: t("drive.label.sharer"), value: sharer }]),
    { label: t("drive.label.path"), value: path, mono: true },
    { label: t("drive.label.type"), value: typeLabel(t, entry) },
    ...(entry.size === null ? [] : [{ label: t("drive.label.size"), value: t("drive.label.size_exact", { size: fileSizeText(entry.size), bytes: countText(entry.size) }) }]),
    ...(entry.modified === null ? [] : [{ label: t("drive.label.modified"), value: formatStamp(entry.modified / 1000) }])
  ];
}

/** Whether an entry stands as its own small picture at a mark of this size. */
export function showsThumbnail(entry: FileEntry, mark: number): boolean {
  return mark >= 48 && entry.kind === "file" && previewKind(entry.name) === "image" && (entry.size ?? Infinity) <= THUMBNAIL_MOST_BYTES;
}

export function entryIcon(entry: FileEntry, open = false): string {
  return entry.kind === "folder" ? folderIcon(entry.name, open) : entry.kind === "file" ? fileIcon(entry.name) : "i-material-symbols-draft-outline";
}
