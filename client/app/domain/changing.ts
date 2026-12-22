import { ref } from "vue";
import { refusalText } from "./refusals";

import type { FileConflict } from "../../shared/types";
import type { useIsland } from "bmo-ui/app/domain/island";
import type { Translate } from "bmo-ui/shared/wording";

// How the screen runs a change: one at a time, its failure said, and names that collide asked about
// (docs/files.md, "Changing files").

/** How colliding names are settled once asked. */
type Settling = Exclude<FileConflict, "refuse">;

// What a refused change's body carries, where the names collided.
function collided(error: unknown): string[] | null {
  const failed = error as { statusCode?: unknown; data?: { data?: { names?: unknown }; names?: unknown } } | null;
  const names = failed?.data?.data?.names ?? failed?.data?.names;

  return failed?.statusCode === 409 && Array.isArray(names) ? (names as string[]) : null;
}

export function useChanging(t: Translate, island: ReturnType<typeof useIsland>, refreshSpace: () => Promise<void>) {
  // Whether a change is under way, which holds the next one back.
  const changing = ref(false);
  const conflictOpen = ref(false);
  const conflictNames = ref<string[]>([]);
  let conflictAnswer: ((choice: Settling | null) => void) | null = null;

  /** The names a change would land on, asked about once: how to settle them, or null to give it up. */
  function askConflict(names: string[]): Promise<Settling | null> {
    conflictNames.value = names;
    conflictOpen.value = true;

    return new Promise((done) => {
      conflictAnswer = done;
    });
  }

  function onConflictAnswer(choice: Settling | null): void {
    conflictAnswer?.(choice);
    conflictAnswer = null;
  }

  /** A change run once refusing collisions, and again settled as asked where names collided. */
  async function settled<T>(run: (conflict: FileConflict) => Promise<T>, first: FileConflict = "refuse"): Promise<T | null> {
    try {
      return await run(first);
    } catch (error) {
      const names = collided(error);

      if (names === null || first !== "refuse") throw error;

      const choice = await askConflict(names);

      return choice === null ? null : await run(choice);
    }
  }

  /** A change held so only one runs at a time, its failure said where it stands. */
  async function change(work: () => Promise<void>): Promise<void> {
    if (changing.value) return;

    changing.value = true;

    try {
      await work();
    } catch (error) {
      island.say({ tone: "error", title: refusalText(t, error, t("drive.error.change_failed")) });
    } finally {
      changing.value = false;
      void refreshSpace();
    }
  }

  return { changing, conflictOpen, conflictNames, onConflictAnswer, settled, change };
}
