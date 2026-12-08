**English** | [한국어](README.ko.md) | [日本語](README.ja.md) | [简体中文](README.zh-CN.md)

# bmo-drive

The file viewer as one service with its own API: this machine's drives, its Garage and the nodes'
volumes walked as places by the people the relations say reach them, each owner's own BMO drive with its quota, what stands there
read and changed, the share links that hand one file or folder to someone with no token, and the member
shares that let members of the reader's company read one. Beside the service the binary carries its command, `bmo-drive file share`,
its client and its harness plugin, the MCP server `bmo-drive mcp` with the `bmo-drive-mcp` skill. Its hosted tool
`drive` gives a person's supervisor that person's own files: the places they reach, a folder's entries, one file
answered as its text or written down on the machine the call runs on, a folder made, a file written from a path of
this machine, entries moved and copied, an entry deleted for good and one handed out under a link. The last two
are called only on what that person asked in their own words. Every entry acts for the person whose
own words the turn it answers holds, and no entry takes a person, an account or an owner key as an argument, so a
turn that is not one person's own is refused before anything is read; a path of this machine is open only within
the person's own ground. Who reaches what is judged by the account service's relations between accounts, their
organisation and what the drive keeps, never by a rule of the service's own. Every other unit is reached through its API, as `docs/api.md` lists.

## Tests

The testbed's `personal-data` check holds the personal-data rule (`PERSONAL-DATA.md`). The repository
carries the import of the old archive's share links in `tests/import.rs`, and the owners and
their two branches in `tests/owners.rs`: each owner's drive its own alone, the quota judged before bytes
arrive, the quotas and the storage governed through relations, the machines whoever the relations say reaches them, and
share links opening in both branches; member shares in `tests/members.rs`: a file or folder shared with a member
read by that member alone and only while the account service holds the member's relation, the share ended and the
reading refused again; who reaches which machine in `tests/reach.rs`; the console
face in `tests/console.rs`: the manifest the service serves read through bmo-ui's own reading on the release
`client/vendor/` holds, run with Bun by bmo-console-face, the face wired to the console's credential, and
the drive's own guard of every other route; links on a volume in
`tests/links.rs`: a path walking back into itself refused, a link to a folder beside walked once, each link's
target listed and a folder's zip ending over links; and the Files screen in `tests/screen.rs`, its modules run
with Bun the same way: where it opens, from the place memory, and the branch of what is shared with the owner,
each share a read-only place read through the member's own roads. `cargo test` runs them all. The bundle carries
its browser tests in `client/tests/`: the Files screen stands on its own in a small Nuxt host there, served by its
dev server with the bundle's own words and driven in Chromium against a stand-in of the service, and
`tests/browser/files-upload.test.ts` drops and pastes files into the open folder, pastes a picture the browser
names at the paste, pastes into the rename field and pastes entries copied on the screen, and
`tests/browser/files-view.test.ts` chooses the view from the toolbar at a wide window and at a phone's width, and
`tests/words/packs.test.ts` holds the language pack's four locales to the same keys and placeholders. The bundle's check,
`bun run check` inside `client/` (its frozen install, its typecheck and its browser tests), stands beside them.
The hosted tool's entries stand in
`tests/tool.rs`: every entry asking the receiver whose account it acts for before any call of the service, two
people of a scratch store answered apart and never from one another's key, a turn holding several people's words
refused with no call sent at all, a supervisor standing for no account of its own refused three ways over the
receiver's own codes, an argument naming an owner refused and reaching nothing, a path of this machine read or
written only within the acting account's own ground; the writing entries carry only the fields their routes
name and answer how the thing now stands, a deletion answers lines and keeps nothing, a link says whom it opens
the entry to, a name already taken is settled only as the person chose, and a download that broke off leaves the
file that stood there standing. The manifest, the schemas, the manual and the entries the executable answers are
held to one another. `docs/inventory.md` lists the tests the old behaviour was held to.

## Layout

| Folder | Holds |
|---|---|
| `src/` | The service, its command, its client, its hosted tool and its MCP server, one crate split into its own modules |
| `examples/` | `tool_schemas`, which writes the hosted tool's schemas into its folder |
| `migrations/` | The store, its tables made by these statements in order |
| `plugin/` | The harness plugin's skill, `skills/bmo-drive-mcp/` |
| `skills/` | The service's skill, handed to a session with the first call of its hosted tool |
| `tools/` | The hosted tool, `drive/`: its manifest, the schemas each entry names and the manual they share |
| `client/` | The console plugin bundle: the Files screen and the file share page, a project of its own, with its build in `client/console/` |
| `deploy/` | The service's user unit |
| `docs/` | The canonical statements of what the service does, and the OpenAPI document |
| `scripts/` | The application's removal from a machine, generated like the declarations |
| `tests/` | The behaviour tests standing so far |

At the root stand the Cargo manifest, `bmo-app.toml` (the one manifest, whose generated readings are
`testbed.toml`, `install.toml`, the unit under `deploy/` and `scripts/remove.sh`), `rustfmt.toml`, `CLAUDE.md`,
`PERSONAL-DATA.md`, `korean-ledger.json`, `settings.toml`, `settings.local.toml.example` (the example of
the local settings a deployment gives) and `LICENSE`.

## The console plugin bundle

`client/` holds the Files screen and its file share page on top of bmo-ui, a bundle of bmo-ui's console
plugin contract (bmo-ui's `docs/console-bundles.md`); what this service chooses within it is
`docs/api.md`, 「The console face」. Its words stand in its own pack, `client/i18n/`, one file to a locale,
under `drive.*`, with `drive.error.<code>` for each refusal code of `docs/api.md`.

- **The build.** `bun run bundle` builds `client/dist/` from the screens' sources on bmo-ui's bundle build,
  which leaves the libraries a console shares unbundled and writes the layer the bundle is built on: the
  module `bundle.js`, whose default export holds the two pages' routes, the stylesheet `bundle.css`, the
  utility classes the screens use on the layer's tokens, `words.json`, the language pack as one object keyed
  by locale, and `layer.json`. The components and the Vue and Nuxt functions the pages use without importing
  them are imported in the build, which stands in `client/console/`. The building machine builds the folder and
  copies it into each release, and the service answers its files with its manifest.
- **The layer.** `client/vendor/` holds bmo-ui's release file as bmo-ui's release verb wrote it, the one
  bmo-chat's `shared-versions.toml` pins; the bundle is installed, built and typechecked against it. The
  component library stands at the exact version that release names, and the install applies the layer's own
  patches for it, its primitives and its icons, kept in `client/patches/`: a patch applies to the exact version
  it names alone. The
  Nuxt configuration in `client/` serves the typecheck alone.
- **The types.** The screen's types of the service's answers are generated from `docs/openapi.json` into
  `client/shared/openapi.ts` by `bun run api`.

## Documents

| Document | States |
|---|---|
| `docs/files.md` | The file viewer: the machines, the places, the fence, reading, changing, protected locations, share links and member shares |
| `docs/api.md` | The routes, their answers and refusals, the events, the command, the harness plugin, the client, the calls to other units and the settings |
| `docs/openapi.json` | The same contract in machine form, generated by `bmo-drive openapi` |
| `docs/inventory.md` | What this repository takes from the old repository, with each set's count and source |
| `PERSONAL-DATA.md` | What may never stand in this repository: a person's name, address, path, device or network details, a room member's, a company's, or a line of an actual conversation, and the check that holds it |

## Version

The version is the set's, read off the git tag when a build is made; the crate's version is a placeholder that
never moves (`docs/api.md`, 「Versions」).

## License

MIT. The full text stands in `LICENSE`.
