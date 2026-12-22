import { ref } from "vue";
import { endBookmark, makeBookmark, readBookmarks } from "./drive";
import { sharedItemOf } from "./files";
import { refusalText } from "./refusals";

import type { Ref } from "vue";
import type { FileBookmark, FilePlaces } from "../../shared/types";
import type { ContextMenuItem } from "@nuxt/ui";
import type { useIsland } from "bmo-ui/app/domain/island";
import type { Translate } from "bmo-ui/shared/wording";

// The owner's bookmarks as the screen holds them: their reading, and the menu entries that make and end them
// (docs/files.md, "Bookmarks").

export function useBookmarking(t: Translate, places: Ref<FilePlaces | null>, island: ReturnType<typeof useIsland>) {
  // The owner's bookmarks, null until they are first read, and why the last reading of them failed.
  const bookmarks = ref<FileBookmark[] | null>(null);
  const bookmarksFailure = ref<string | null>(null);
  // The reading of the bookmarks asked last: an earlier one answering late never takes its place.
  let bookmarksAsked = 0;

  async function loadBookmarks(): Promise<void> {
    const mine = ++bookmarksAsked;

    try {
      const read = await readBookmarks();

      if (mine !== bookmarksAsked) return;

      bookmarks.value = read;
      bookmarksFailure.value = null;
    } catch (error) {
      if (mine === bookmarksAsked) bookmarksFailure.value = refusalText(t, error, t("drive.error.bookmarks_failed"));
    }
  }

  /** A bookmark made or ended, a refusal said, and the bookmarks read again either way. */
  async function changeBookmarks(work: () => Promise<unknown>, fallback: string): Promise<void> {
    try {
      await work();
    } catch (error) {
      island.say({ tone: "error", title: refusalText(t, error, fallback) });
    }

    await loadBookmarks();
  }

  function unbookmarkItem(id: number): ContextMenuItem {
    return { label: t("drive.action.unbookmark"), icon: "i-material-symbols-bookmark-remove-outline", onSelect: () => void changeBookmarks(() => endBookmark(id), t("drive.error.unbookmark_failed")) };
  }

  /** The menu entry that bookmarks an entry or lets its standing bookmark go; a share's place offers none. */
  function bookmarkItems(place: string, path: string): ContextMenuItem[] {
    if (sharedItemOf(places.value, place) !== null) return [];

    const standing = bookmarks.value?.find((one) => one.place === place && one.path === path);

    if (standing !== undefined) return [unbookmarkItem(standing.id)];

    return [{ label: t("drive.action.bookmark"), icon: "i-material-symbols-bookmark-add-outline", onSelect: () => void changeBookmarks(() => makeBookmark(place, path), t("drive.error.bookmark_failed")) }];
  }

  return { bookmarks, bookmarksFailure, loadBookmarks, bookmarkItems, unbookmarkItem };
}
