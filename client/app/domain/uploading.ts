import { ref } from "vue";
import { countText } from "bmo-ui/app/domain/numbers";
import { makeFolder, sendFile } from "./drive";
import { joinPath } from "./files";

import type { useChanging } from "./changing";
import type { FolderAt } from "./files";
import type { Dropped } from "./transfers";
import type { FileConflict } from "../../shared/types";
import type { FilesUploading } from "bmo-ui/app/components/FilesProgress.vue";
import type { useIsland } from "bmo-ui/app/domain/island";
import type { Translate } from "bmo-ui/shared/wording";

// Uploads into a folder and how far the one under way has come (docs/files.md, "Changing files").

type Changing = Pick<ReturnType<typeof useChanging>, "change" | "settled">;

export function useUploading(t: Translate, island: ReturnType<typeof useIsland>, { change, settled }: Changing, refreshAfter: (folders: readonly FolderAt[]) => Promise<void>) {
  const uploading = ref<FilesUploading | null>(null);

  /** What was dropped or picked, uploaded into a folder: each folder made — merged where it stands — and each file sent. */
  function upload(into: FolderAt, items: Dropped[]): void {
    const files = items.filter((one): one is Extract<Dropped, { kind: "file" }> => one.kind === "file");
    const all = files.reduce((sum, one) => sum + one.file.size, 0);

    if (items.length === 0) return;

    void change(async () => {
      let sentBefore = 0;
      let done = 0;
      // How collisions are settled once asked: for every file after the first that collides.
      let decided: FileConflict = "refuse";

      uploading.value = { done: 0, all: files.length, sent: 0, bytes: all };

      try {
        for (const item of items) {
          if (item.kind === "folder") {
            await makeFolder(into.place, joinPath(into.path, item.path), "skip");
            continue;
          }

          const sent: FileConflict | null = await settled(async (conflict) => {
            await sendFile(
              into,
              item.path,
              item.file,
              conflict,
              (bytes) => {
                uploading.value = { done, all: files.length, sent: sentBefore + bytes, bytes: all };
              },
              t("drive.error.upload_failed")
            );

            return conflict;
          }, decided);

          if (sent === null) break;

          decided = sent;
          sentBefore += item.file.size;
          done += 1;
          uploading.value = { done, all: files.length, sent: sentBefore, bytes: all };
        }

        if (done > 0) island.say({ tone: "success", title: t("drive.message.uploaded", { n: countText(done) }) });
      } finally {
        uploading.value = null;
        await refreshAfter([into]);
      }
    });
  }

  return { uploading, upload };
}
