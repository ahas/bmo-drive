<template>
  <!-- One office file of a place, opened in the office engine (docs/files.md, "Office files"): the engine's page fills
       the screen in a frame of its own. Above it stands the screen's own row: the way back to the file's folder at its
       left end with the file's name, its download at the right end. -->
  <UDashboardPanel id="files-office" :ui="{ body: 'p-0 sm:p-0 gap-0 sm:gap-0 overflow-hidden [&>*]:max-w-none' }">
    <template #header>
      <UDashboardNavbar v-if="consoleBar === null" :title="$t('drive.title')" icon="i-material-symbols-folder-open-outline" />

      <UDashboardToolbar :ui="{ left: 'min-w-0 flex-1', right: 'shrink-0' }" data-office-row>
        <template #left>
          <HintTip class="flex" :text="$t('drive.action.back')" press>
            <UButton size="sm" color="neutral" variant="ghost" icon="i-material-symbols-arrow-back" :aria-label="$t('drive.action.back')" data-back @click="goBack" />
          </HintTip>
          <span class="min-w-0 truncate text-sm font-medium text-highlighted" :title="name" data-office-name>{{ name }}</span>
        </template>

        <template #right>
          <UBadge v-if="readOnly" color="neutral" variant="subtle" icon="i-material-symbols-lock-outline" :label="$t('drive.label.read_only')" data-office-read-only />
          <HintTip class="flex" :text="$t('drive.action.download')" press>
            <UButton
              :to="downloadUrl"
              :disabled="downloadUrl === ''"
              external
              download
              size="sm"
              color="neutral"
              variant="ghost"
              icon="i-material-symbols-download"
              :aria-label="$t('drive.action.download')"
            />
          </HintTip>
        </template>
      </UDashboardToolbar>
    </template>

    <template #body>
      <div v-if="failed !== ''" role="alert" class="flex flex-wrap items-center gap-2 p-4">
        <p class="text-sm text-error">{{ failed }}</p>
        <UButton class="ms-auto" size="sm" color="neutral" variant="subtle" icon="i-material-symbols-refresh" :label="$t('drive.action.refresh')" @click="openFile" />
      </div>

      <!-- The engine's page is opened by a form posting the reader's token into the frame, never by an address that
           would carry the token in the browser's history. The frame is laid out from the start, so the engine
           measures the room it is drawn in, and a skeleton covers it until the engine's page stands. -->
      <div v-else class="relative flex min-h-0 flex-1 flex-col">
        <form ref="form" method="post" :target="frameName" class="hidden">
          <input type="hidden" name="access_token" />
          <input type="hidden" name="access_token_ttl" />
        </form>
        <iframe ref="frame" :name="frameName" :title="name" allow="clipboard-read; clipboard-write; fullscreen" class="block min-h-0 w-full flex-1 border-0" data-office-frame />

        <ContentSkeleton v-if="!loaded" class="absolute inset-0 bg-default p-4" :label="$t('drive.status.file_opening')">
          <SkeletonText :lines="8" size="base" last-width="w-2/5" />
        </ContentSkeleton>
      </div>
    </template>
  </UDashboardPanel>
</template>

<script setup lang="ts">
import { useI18n } from "vue-i18n";
import { contentUrl, readRoad } from "../../domain/drive";
import { lastName, parentPath } from "../../domain/files";
import { engineStands, hostReady, openOffice } from "../../domain/office";
import { CONSOLE_PEOPLE } from "../../domain/people";
import { refusalText } from "../../domain/refusals";

import type { PlaceRoad } from "../../domain/drive";
import type { ConsolePeople } from "../../domain/people";

definePageMeta({ consoleTitleBar: true });
const consoleBar = inject<object | null>("bmo-console-title-bar", null);
const people = inject<ConsolePeople | null>(CONSOLE_PEOPLE, null);

const { t, locale } = useI18n();
const route = useRoute();
const router = useRouter();
const frameName = `drive-office-${useId()}`;

const place = computed(() => (typeof route.query.place === "string" ? route.query.place : ""));
const path = computed(() => (typeof route.query.path === "string" ? route.query.path : ""));
const name = computed(() => lastName(path.value));
const folder = computed(() => parentPath(path.value) ?? "");

const form = useTemplateRef<HTMLFormElement>("form");
const frame = useTemplateRef<HTMLIFrameElement>("frame");
const road = shallowRef<PlaceRoad | null>(null);
const readOnly = ref(false);
const failed = ref("");
const loaded = ref(false);

const downloadUrl = computed(() =>
  road.value === null ? "" : contentUrl(road.value, { place: place.value, path: folder.value, name: name.value }, { download: true })
);

let generation = 0;

async function openFile(): Promise<void> {
  const mine = ++generation;

  road.value = null;
  readOnly.value = false;
  failed.value = "";
  loaded.value = false;

  if (place.value === "" || path.value === "") {
    failed.value = t("drive.error.open_failed");
    return;
  }

  try {
    const [reached, reader] = await Promise.all([readRoad(place.value), people?.me().catch(() => null)]);

    if (mine !== generation) return;

    road.value = reached;

    const opened = await openOffice(reached, path.value, reader?.name, String(locale.value).split("-")[0] ?? "en");

    if (mine !== generation) return;

    readOnly.value = !opened.editable;
    await nextTick();

    const posted = form.value;

    if (posted === null) return;

    posted.action = opened.action;
    (posted.elements.namedItem("access_token") as HTMLInputElement).value = opened.accessToken;
    (posted.elements.namedItem("access_token_ttl") as HTMLInputElement).value = String(opened.accessTokenTtl);
    posted.submit();
  } catch (error) {
    if (mine === generation) failed.value = refusalText(t, error, t("drive.error.open_failed"));
  }
}

// Only the engine's page in this frame is heard: once its frame stands it is told the screen listens, and the
// skeleton gives way to the engine's own page.
function onMessage(event: MessageEvent): void {
  const engine = frame.value?.contentWindow ?? null;

  if (engine === null || event.source !== engine || event.origin !== window.location.origin || !engineStands(event.data)) return;

  engine.postMessage(hostReady(), window.location.origin);
  loaded.value = true;
}

// The way back goes to the screen the file was opened from, else to the file's folder with the file chosen.
function goBack(): void {
  const before = (window.history.state as { back?: unknown } | null)?.back;

  if (typeof before === "string" && (before === "/files" || before.startsWith("/files?"))) router.back();
  else void router.push({ path: "/files", query: { place: place.value, ...(folder.value === "" ? {} : { path: folder.value }), file: name.value } });
}

watch([place, path], () => void openFile());

onMounted(() => {
  window.addEventListener("message", onMessage);
  void openFile();
});

onBeforeUnmount(() => window.removeEventListener("message", onMessage));
</script>
