import { describe, expect, test } from "bun:test";

import { engineStands, hostReady, officeMode, officeRoute } from "../../app/domain/office";

// How a place's office files open in the office engine (docs/files.md, "Office files"): which open by their
// extension, the screen's address for one, and the one message of the engine's page the screen acts on.

const OFFERED = { edit: ["docx", "xlsx"], view: ["doc"] };

describe("an office file", () => {
  test("opens by its extension in any case, changed in place or shown alone as the engine offers", () => {
    expect(officeMode(OFFERED, "Plan.DOCX")).toBe("edit");
    expect(officeMode(OFFERED, "old.doc")).toBe("view");
    expect(officeMode(OFFERED, "notes.txt")).toBeNull();
    expect(officeMode(OFFERED, "docx")).toBeNull();
    expect(officeMode({ edit: [], view: [] }, "Plan.docx")).toBeNull();
    expect(officeMode(null, "Plan.docx")).toBeNull();
  });

  test("opens on its own screen under its place and path", () => {
    expect(officeRoute("drive", "docs/plan.docx")).toEqual({ path: "/files/office", query: { place: "drive", path: "docs/plan.docx" } });
  });

  test("is shown once the engine's page says its frame stands, and that page is told the screen hears it", () => {
    const ready = { MessageId: "App_LoadingStatus", Values: { Status: "Frame_Ready" } };

    expect(engineStands(JSON.stringify(ready))).toBe(true);
    expect(engineStands(ready)).toBe(true);
    expect(engineStands(JSON.stringify({ MessageId: "App_LoadingStatus", Values: { Status: "Document_Loaded" } }))).toBe(false);
    expect(engineStands("not json")).toBe(false);
    expect(engineStands(null)).toBe(false);
    expect(JSON.parse(hostReady())).toEqual({ MessageId: "Host_PostmessageReady" });
  });
});
