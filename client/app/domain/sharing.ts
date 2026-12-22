import { computed } from "vue";
import { changeMember, endMember, endShare, makeShare, readMembers, readShares, shareMembers } from "./drive";
import { personOf } from "./people";
import { spanSeconds } from "../../shared/config";

import type { ComputedRef, Ref } from "vue";
import type { ConsolePeople } from "./people";
import type { FileMemberView, FileShareView } from "../../shared/types";
import type { ShareRoad } from "bmo-ui/app/domain/share-links";
import type { ShareMemberRoad } from "bmo-ui/app/domain/share-members";

// The roads the share dialog goes by for one entry: its link and, where the console offers a people
// directory, its members (docs/files.md).

/** The entry a share link is being made or read for. */
export interface ShareTarget {
  place: string;
  path: string;
  name: string;
}

export function useSharing(shareTarget: Ref<ShareTarget | null>, people: ConsolePeople | null): { shareRoad: ComputedRef<ShareRoad>; memberRoad: ComputedRef<ShareMemberRoad | undefined> } {
  // The road the share dialog goes by: each link's page is the address the service answers with it.
  const shareRoad = computed<ShareRoad>(() => {
    const target = shareTarget.value;
    const entry = { place: target?.place ?? "", path: target?.path ?? "" };
    const pages = new Map<string, string>();
    const known = (share: FileShareView): FileShareView => {
      pages.set(share.token, share.url);

      return share;
    };

    return {
      page: (link) => pages.get(link.token) ?? "",
      read: async () => {
        const found = (await readShares()).find((one) => one.place === entry.place && one.path === entry.path);

        return found === undefined ? null : known(found);
      },
      make: async (span) => known(await makeShare(entry.place, entry.path, spanSeconds(span))),
      remove: async (link) => endShare(link.token)
    };
  });

  // The road the share dialog's member part goes by: people found and named through the console's directory,
  // who the entry is shared with kept by the service. Each member's share number is held as it is read or
  // made, since a change and a removal name the share rather than the person. It grants read alone, the one
  // permission the service keeps for a member. With no directory there is none, and the dialog shares by link
  // alone.
  const memberRoad = computed<ShareMemberRoad | undefined>(() => {
    const target = shareTarget.value;
    const directory = people;

    if (directory === null || target === null) return undefined;

    const ids = new Map<string, number>();
    const held = (members: FileMemberView[]): FileMemberView[] => {
      for (const member of members) ids.set(member.user, member.id);

      return members;
    };
    const idOf = (user: string): number => {
      const id = ids.get(user);

      if (id === undefined) throw new Error(`no member share is held for ${user}`);

      return id;
    };

    return {
      search: (words) => directory.search(words),
      read: async () => {
        const members = held(await readMembers(target.place, target.path));

        return Promise.all(members.map(async (member) => ({ person: await personOf(directory, member.user), permission: member.permission })));
      },
      share: async (users, permission) => {
        held(await shareMembers(target.place, target.path, users, permission));
      },
      change: (user, permission) => changeMember(idOf(user), permission),
      remove: async (user) => {
        await endMember(idOf(user));
        ids.delete(user);
      },
      permissions: ["read"]
    };
  });

  return { shareRoad, memberRoad };
}
