import FilesPage from "../app/pages/files/index.vue";
import OfficePage from "../app/pages/files/office.vue";
import SharePage from "../app/pages/files/share/[token].vue";

import "./screens.css";

import type { ConsoleBundleModule } from "bmo-ui/shared/console-manifest";

// The console bundle's module (README.md, "The console plugin bundle"): the Files screen, the office
// file screen and the file share page under the screen path, each with the meta its page states for a Nuxt build, since the page's own
// meta call does nothing here.
const bundle: ConsoleBundleModule = {
  routes: [
    { path: "/files", name: "files", meta: { consoleTitleBar: true }, component: FilesPage },
    { path: "/files/office", name: "files-office", meta: { consoleTitleBar: true }, component: OfficePage },
    { path: "/files/share/:token", name: "files-share-token", meta: { layout: false }, component: SharePage }
  ]
};

export default bundle;
