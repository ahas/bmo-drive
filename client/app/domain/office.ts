import { relayCall } from "bmo-ui/app/domain/relay";
import { lastName } from "./files";

import type { components } from "../../shared/openapi";
import type { PlaceRoad } from "./drive";

type Wire = components["schemas"];

// Office files on the Files screen (docs/files.md, "Office files"): the drive opens a session on the file and names the
// service filling the office slot, which says which extensions it reads and answers its page for the file.

/** The office engine's name as the console calls it, asked each time so one plugged in later is found. */
async function readEngine(): Promise<string | null> {
  return (await relayCall<Wire["OfficeEngine"]>("drive", "/office/engine")).service ?? null;
}

/** The extensions the engine edits and those it only shows. */
export interface OfficeFormats {
  edit: string[];
  view: string[];
}

let formats: Promise<OfficeFormats> | null = null;

/** The extensions the engine reads, read once; none, and asked again next time, where no engine stands or a call fails. */
export function readOfficeFormats(): Promise<OfficeFormats> {
  const none = (): OfficeFormats => {
    formats = null;

    return { edit: [], view: [] };
  };

  formats ??= readEngine()
    .then((engine) => (engine === null ? none() : relayCall<OfficeFormats>(engine, "/office/formats")))
    .catch(none);

  return formats;
}

/** How a file of this name opens in the engine, none where its extension is not one the engine reads. */
export function officeMode(offered: OfficeFormats | null, name: string): "edit" | "view" | null {
  const dot = name.lastIndexOf(".");
  const extension = dot < 0 ? "" : name.slice(dot + 1).toLowerCase();

  if (offered === null || extension === "") return null;
  if (offered.edit.includes(extension)) return "edit";
  if (offered.view.includes(extension)) return "view";

  return null;
}

/** The screen one file of a place opens at. */
export function officeRoute(place: string, path: string): { path: string; query: { place: string; path: string } } {
  return { path: "/files/office", query: { place, path } };
}

/** What the screen posts into the engine's frame, and whether the file is changed there. */
export interface OfficePage {
  action: string;
  accessToken: string;
  accessTokenTtl: number;
  editable: boolean;
}

/** A file opened to the engine for this reader, the engine's words in `language`. */
export async function openOffice(road: PlaceRoad, path: string, reader: string | undefined, language: string): Promise<OfficePage> {
  const engine = await readEngine();

  if (engine === null) throw new Error("No office engine stands.");

  const session = await road.office(path, reader);
  const page = await relayCall<{ action: string; edits: boolean }>(engine, "/office/hosted", {
    method: "POST",
    body: { source: session.source, name: lastName(path), language }
  });

  return {
    action: page.action,
    accessToken: session.accessToken,
    accessTokenTtl: session.accessTokenTtl,
    editable: session.editable && page.edits
  };
}

/** Whether a message from the engine's page says its frame stands, read from the JSON the engine posts. */
export function engineStands(data: unknown): boolean {
  let read: unknown = data;

  if (typeof data === "string") {
    try {
      read = JSON.parse(data);
    } catch {
      return false;
    }
  }

  if (typeof read !== "object" || read === null) return false;

  const { MessageId, Values } = read as { MessageId?: unknown; Values?: { Status?: unknown } };

  return MessageId === "App_LoadingStatus" && Values?.Status === "Frame_Ready";
}

/** The message telling the engine's page the screen hears it, which it waits on before it sends the rest. */
export function hostReady(): string {
  return JSON.stringify({ MessageId: "Host_PostmessageReady" });
}
