import type { BrowserContext, Route } from "playwright-core";

import type { components } from "../../shared/openapi";

type Wire = components["schemas"];

// A stand-in for the drive service behind the screen's relay address (docs/api.md): an owner who does not
// reach this machine's node, with the drive, its one folder `docs` and the file `readme.txt` in it, and what is uploaded
// kept, so a listing read again holds it. It answers only the routes the screen reads on opening a folder and on
// choosing a file, the upload's content route, and the copy and office session routes, which it records and answers
// as done; any other is answered 404 and counted, so a test sees a route the screen began asking that the stand-in
// does not hold. The artifact service's office formats are answered as no engine standing. The
// length a request goes with is the browser's network's own, set below where a test's interception reads it, so
// what the stand-in keeps of an upload is the bytes that came. Where it is asked for nodes, the owner also reaches
// two: `alpha`, one drive of two volumes, and `beta`, one of one, each volume holding the folders
// `projects/deep/end`.

export const DRIVE = "drive";

export const OFFICE_TOKEN = "office-token";
export const OFFICE_TOKEN_TTL = 1_790_000_000_000;

/** One file written through the content route, as it arrived. */
export interface Upload {
  // The folder it was written into, and its name there.
  folder: string;
  name: string;
  conflict: string | null;
  bytes: number;
}

/** One copy asked for: the entries' paths and the folder they go into. */
export interface Copy {
  paths: string[];
  to: string;
}

/** One office session asked for: its route past the relay and what was sent. */
export interface OfficeAsked {
  route: string;
  body: unknown;
}

export interface StandIn {
  uploads: Upload[];
  copies: Copy[];
  offices: OfficeAsked[];
  // What is shared with the owner.
  shared: Wire["Shared"][];
  // The routes asked that the stand-in does not answer, as `METHOD path`.
  unanswered: string[];
  // Whether the owner reaches the two nodes.
  nodes: boolean;
  // While set, the node `alpha` is not answered for until it settles.
  held: Promise<void> | null;
}

export function standIn(options: { nodes?: boolean } = {}): StandIn {
  return { uploads: [], copies: [], offices: [], shared: [], unanswered: [], nodes: options.nodes ?? false, held: null };
}

const NODE_MOUNTS: Record<string, string[]> = { alpha: ["/", "/data"], beta: ["/"] };

const NODE_FOLDERS: Record<string, string> = { "": "projects", projects: "deep", "projects/deep": "end" };

function machine(nodeName: string): Wire["Machine"] {
  const volumes = (NODE_MOUNTS[nodeName] ?? []).map((mount) => ({ fsType: "ext4", mount, placeName: `node:${nodeName}:${mount}` }));

  return { name: nodeName, nodeName, drives: [{ byteCount: null, key: "disk", kind: "ssd", name: `${nodeName} disk`, volumes }] };
}

const NOW = Date.UTC(2026, 10, 1, 9);

function entry(folder: string, name: string, kind: Wire["EntryKind"], bytes: number | null, place = DRIVE): Wire["Entry"] {
  return { name, kind, path: folder === "" ? name : `${folder}/${name}`, placeName: place, byteCount: bytes, changedAt: NOW, linkTarget: null };
}

// What stands in a folder: the folder `docs` at the top, the file `readme.txt` in it, and every file uploaded
// into the folder.
function listing(state: StandIn, folder: string): Wire["Entry"][] {
  const made = state.uploads.filter((one) => one.folder === folder).map((one) => entry(folder, one.name, "file", one.bytes));
  const standing = folder === "" ? [entry("", "docs", "folder", null)] : folder === "docs" ? [entry("docs", "readme.txt", "file", 6)] : [];

  return [...standing, ...made];
}

const OWNER: Wire["Owner"] = { thisMachine: false, ownerKey: "owner-a", quotaBytes: 5 * 1024 ** 3, usedBytes: 0 };

const PLACE: Wire["Place"] = {
  name: DRIVE,
  kind: "drive",
  label: DRIVE,
  driveKey: null,
  freeBytes: null,
  mount: null,
  nodeName: null,
  reason: null,
  reasonCode: null
};

type Answer = { status: number; body?: unknown; text?: string };

// What the stand-in answers one call, by its method, its path past the relay's `/drive` and its query.
function answer(state: StandIn, method: string, path: string, query: URLSearchParams, body: Buffer | null): Answer | null {
  const parts = path.split("/").filter((part) => part !== "").map(decodeURIComponent);

  if (method === "GET" && path === "/owner") return { status: 200, body: OWNER };
  if (method === "GET" && path === "/places") return { status: 200, body: { items: [PLACE], more: false } };
  // The screen reads the node list beside the places.
  if (method === "GET" && path === "/nodes") {
    const items = state.nodes ? Object.keys(NODE_MOUNTS).map((name) => ({ name, label: name })) : [];

    return { status: 200, body: { items, more: false } };
  }

  if (state.nodes && method === "GET" && path === "/machine") return { status: 200, body: machine(query.get("nodeName") ?? "") };
  if (method === "GET" && path === "/shared") return { status: 200, body: { items: state.shared, more: false } };

  // A file shared with the owner is opened to be shown alone, the owner's own to be changed.
  if (method === "POST" && parts.at(-1) === "office") {
    const session: Wire["OfficeSession"] = {
      source: "http://drive.invalid/wopi/files/f",
      accessToken: OFFICE_TOKEN,
      accessTokenTtl: OFFICE_TOKEN_TTL,
      editable: parts[0] !== "shared"
    };

    state.offices.push({ route: parts.join("/"), body: JSON.parse(body?.toString() ?? "{}") });

    return { status: 200, body: session };
  }

  if (method === "POST" && path === `/places/${DRIVE}/copies`) {
    const asked = JSON.parse(body?.toString() ?? "{}") as { paths: string[]; to: string };
    const items = asked.paths.map((one) => entry(asked.to, `copied ${one.slice(one.lastIndexOf("/") + 1)}`, "file", 6));

    state.copies.push({ paths: asked.paths, to: asked.to });

    return { status: 200, body: { items, more: false, totalCount: items.length } };
  }

  if (state.nodes && method === "GET" && parts[0] === "places" && parts[1]?.startsWith("node:") === true && parts[2] === "entries" && parts.length === 3) {
    const folder = query.get("path") ?? "";
    const inner = NODE_FOLDERS[folder];
    const items = inner === undefined ? [] : [entry(folder, inner, "folder", null, parts[1])];

    return { status: 200, body: { items, more: false, totalCount: items.length } };
  }

  if (parts[0] !== "places" || parts[1] !== DRIVE || parts[2] !== "entries") return null;

  if (method === "GET" && parts.length === 3) {
    const items = listing(state, query.get("path") ?? "");

    return { status: 200, body: { items, more: false, totalCount: items.length } };
  }

  // An office file is a zip, whose head is no text.
  if (method === "GET" && parts.length === 5 && parts[4] === "content") return { status: 200, text: parts[3]?.endsWith(".docx") === true ? "PK\u0003\u0004\u0000\u0000" : "readme" };

  if (method === "PUT" && parts.length === 5 && parts[4] === "content") {
    const written = parts[3] ?? "";
    const at = written.lastIndexOf("/");

    state.uploads.push({
      folder: at === -1 ? "" : written.slice(0, at),
      name: written.slice(at + 1),
      conflict: query.get("conflict"),
      bytes: body?.length ?? 0
    });

    return { status: 201, body: entry(at === -1 ? "" : written.slice(0, at), written.slice(at + 1), "file", body?.length ?? 0) };
  }

  return null;
}

// The stand-in put behind the screen's calls in a browser context: every fetch the page makes under the relay's
// `/drive`. A page load is the screen's own and goes to the server.
export async function standBehind(context: BrowserContext, state: StandIn): Promise<void> {
  await context.route(
    (url) => url.pathname.startsWith(`/${DRIVE}/`),
    async (route: Route) => {
      const request = route.request();

      if (!["fetch", "xhr", "eventsource"].includes(request.resourceType())) return route.continue();

      const url = new URL(request.url());
      const path = url.pathname.slice(`/${DRIVE}`.length);

      if (path === "/machine" && url.searchParams.get("nodeName") === "alpha") await state.held;

      const given = answer(state, request.method(), path, url.searchParams, request.postDataBuffer());

      if (given === null) {
        state.unanswered.push(`${request.method()} ${path}`);

        return route.fulfill({ status: 404, contentType: "application/json", body: JSON.stringify({ code: "not-found", error: "Not in the stand-in." }) });
      }

      if (given.text !== undefined) return route.fulfill({ status: given.status, contentType: "text/plain", body: given.text });

      return route.fulfill({ status: given.status, contentType: "application/json", body: JSON.stringify(given.body ?? null) });
    }
  );
  // The screen asks the artifact service which extensions its office engine reads; behind the stand-in no engine
  // stands, and a test that stands one routes it after this.
  await context.route(
    (url) => url.pathname === "/artifact/office/formats",
    (route: Route) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ edit: [], view: [] }) })
  );
}
