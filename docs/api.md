# The drive service's boundary

Every route this service answers, its command, its harness plugin, its hosted tool, every call it makes and
its settings. What the file viewer does is `docs/files.md`; this document says how it is asked. The routes follow the
common wire format and the API design of bmo-chat's `docs/conventions.md`, which this document does not
restate. The OpenAPI document `docs/openapi.json` is the contract in machine form, generated from the
service's own types by `bmo-drive openapi`. A change to anything here changes this document and that one
in the same commit and follows the version rule (「Versions」).

## Conventions

- **Every route needs `Authorization: Bearer <…>`,** the service's token or the console's, both of the
  settings (「Settings」), or a unit's own key (「Who calls」); a missing bearer is answered 401 `unauthorized`,
  and so is a wrong one where no account service is named. The console face's routes take the console's token
  or the console's key, and answer every other bearer 403 `forbidden` (「The console face」). The office engine's
  `/wopi/…` routes alone take no bearer: each reads a token of its own (「Office files」).
- **Every route but `GET /health`, the console face's (「The console face」), `GET /shares/{token}`,
  `GET /shares/{token}/content` and the `/wopi/…` routes (「Office files」) needs `Owner-Key: <key>`:** the opaque key of the owner the caller acts for
  (「Owners」). One asked without the key or with an empty one is refused 403 `forbidden`; one asked with a key
  longer than 200 characters is refused 400 `bad-request`. An `Owner-Role` a caller sends is passed over.
- **Bodies are JSON both ways, keys in camelCase,** but for a file's bytes written or read and a zip's
  answer.
- **Times are epoch milliseconds.**
- **A refusal** is a non-2xx answer whose body carries a kebab-case `code` and an English sentence under
  `error` (「Refusals」). A conflict carries `names` beside them.
- **A place is named by its name** (「Places」), and a path inside it is names joined by `/`, the empty path
  being the place's top (`docs/files.md`, 「Paths and the fence」). In a route's path, `{placeName}` and
  `{entryPath}` are each one segment, so a `/` or a `:` inside them is written percent-encoded (`%2F`,
  `%3A`) as any URI path parameter is.
- **A list is a page,** `{"items": [...], "more": boolean}`, asked with `after` and `limit`. Each list says
  what its cursor is.
- **A switch in a query** is on where it is `true`.
- **Only the parameters and fields named below are read;** any other a request carries is passed over.

## Who calls

A bearer that is neither token is a unit's key, and the account service answers for it (`POST /callers/check`)
with what the drive's design (`relations.toml`, declared at start) gives the unit:

| routes | the key's unit holds | the person |
|---|---|---|
| `/links/*` | `viewer` on `drive/link-read:root`, asked of the key alone | named by `Owner-Key` |
| `GET /shares/{token}` and its content | `viewer` on `drive/link:*` | none |
| `GET /health` | `viewer` on `drive/health:root` | none |
| the console face | `editor` on `drive/console:root` | the face's own reading of the call |
| every other route | on `drive/screen:*`, `viewer` to read and `editor` to change | named by `Owner-Key` |

- **The person** is the account id in `Owner-Key`: beside its own line above, the unit must act for them
  (`act_for`) and they must hold the relation too, except under `/links`, which judges the key alone. A key that
  is no account id is refused 403.
- **A key naming no person is never the platform:** it passes only where its unit holds the object itself, and a
  route that needs an owner still refuses it.
- **A refusal** is 403 `forbidden`, for a key unknown to the account service or without the relation; 503
  `access-unchecked` where the account service gives no answer.

## Health

`GET /health` answers `ready` (the store is open and migrated), `reason` (null while ready) and `version`.

## Owners

- **The console checks the person.** It signs the person in, decides which owner key stands for their login
  (the login's user on the account service, its id written as a decimal number) and sets `Owner-Key` on every
  request it hands on, replacing any the browser sent, so a browser never chooses its own key.
- **Under a token the service checks its bearer, and nothing of the person.** It takes the owner key as given: an
  opaque string of 1 to 200 characters, compared exactly. A caller holding either token may act for any key (a
  unit's own key is judged for the person it names, 「Who calls」),
  so the console's token is the console's alone and the service's token the harness's and the command's, and the
  hosted tool's where agency's key is refused (「The hosted tool」). Of those, the console and the hosted tool each decide the person before
  setting the key: the console from the sign-in, the hosted tool from the session's holder asked of the
  receiver. Only the harness and the command go by a key the settings name.
- **Who may reach what is judged by relations alone.** The service keeps no rule of its own about any account:
  every judgement is a relation the account service holds between an account, the organisation it stands in and
  what this service keeps (「The account service」), and no key holds a standing of its own here. A key that is
  not an account's id, written as a positive decimal number, holds no relation. Where the account service
  cannot be asked, a route that needs a relation is refused 503 `access-unchecked`.
- **Each owner owns its own space,** the object `drive/space:<key>`: the service writes that relation the first
  time it reaches the key's space in its life and, at its start, for every space standing under its root. Who
  else holds a relation on a space, `admin` among them, is what the account service's relations answer.
- **Each machine is reached by whoever holds `editor` on its node,** the object `agency/node:<name>` the account
  service holds for every node of the node list (「The account service」); its owners and the people of the units
  holding it hold it there as the relations answer. A place of this machine's volumes or Garage stands open to
  whoever holds it on the node the list marks as this machine, a node's volumes to whoever holds it on that
  node: the service lists, walks and changes only those machines. To a key that reaches none `GET /places`
  answers its drive alone, `GET /nodes` answers nothing, and a machine place, this machine or a node asked for,
  is refused 403 `forbidden`, naming the relation and the owner's own drive as the next step. Where the relations
  cannot be asked a machine asked for is refused 503 `access-unchecked`, and where the node list cannot be read
  502 `upstream-failed`; the listing answers the drive alone in both.
- **The storage and the quotas are relations too.** `GET /storage` needs `viewer` on `drive/service:root`;
  `GET /quotas/{ownerKey}` needs `viewer` on that key's space, which its owner holds; `PUT /quotas/{ownerKey}`
  needs `admin` on that key's space. Any other key is refused 403 `forbidden`, naming the relation it lacks.
- **Every other route acts for the key it is given:** the place `drive` is that owner's own space
  (`docs/files.md`, 「The BMO drive」), the share links listed and taken away are that owner's, the member
  shares granted and taken off are that owner's, the member shares read are those whose `member` relation names
  that key (「Member shares」), and the events read are that owner's.

| Method and path | Sends | Answers |
|---|---|---|
| `GET /owner` | | 200, the owner |
| `GET /storage` | | 200, the storage |
| `GET /quotas/{ownerKey}` | | 200, the quota |
| `PUT /quotas/{ownerKey}` | `quotaBytes` | 200, the quota as it now stands |

- **The owner** is what the asking key may reach: `ownerKey` (the key itself, as the request gave it, which
  a screen keeps what it remembers in the browser under), `thisMachine` (whether the key holds `editor` on this
  machine's node, false where it cannot be read), `usedBytes` (the bytes of the files in its space,
  null where the storage cannot be opened) and `quotaBytes` (its quota). A screen draws the machines from the
  places and the node list, which answer only what its owner reaches.
- **The storage** is the settings' statement of where the BMO drive stands and how it is kept: `kind`
  (`local`, `node` or `s3`), `location` (the root folder for `local`, `<node>:<root>` for `node`,
  `s3://<bucket>/<root>` for `s3`), `backup` (the settings' sentence of how it is backed up, null where they
  state none), `defaultQuotaBytes`, and `reason` and `reasonCode` (why it cannot be opened, else null; the
  code is `storage-unready`).
- **A quota** is `ownerKey`, `quotaBytes`, `usedBytes` (null where the
  storage cannot be opened) and `defaulted` (true where no quota was set for the key and the default
  stands). Any key may be asked, a key that never reached its space among them.
- **`PUT /quotas/{ownerKey}`** sets the key's quota to `quotaBytes`, at least 0; `quotaBytes` null or absent
  returns the key to the default. Every key has a quota. A quota set below
  the usage deletes nothing (`docs/files.md`, 「Quotas」).

## Events

`GET /events` is the service's one event stream, as server-sent events. Each event's SSE `event` is its
kind, its `id` the event number, and its `data` `{"id", "kind", "at", "data"}`.

| Kind | When | Inner `data` |
|---|---|---|
| `entry.created` | an entry is made through this service: a folder, a file written where none stood, an entry copied or moved in | the entry |
| `entry.changed` | a file written over through this service | the entry |
| `entry.deleted` | an entry deleted, or moved away, through this service | `placeName` and `path` |
| `share.created` | a share link made | the link |
| `share.deleted` | a share link taken away, or swept once its time has passed | `token` |

- **Only changes made through this service are events.** A file changed on the disk by anything else is
  not seen.
- **Each event is one owner's,** and a reader reads the events of its own owner key alone: a change is the
  owner's it was made for, a link's making and taking away the link's owner's, a link swept the link's
  owner's. The event numbers are the service's one sequence, so a reader's numbers have gaps.
- **A reader resumes** with `Last-Event-ID` or `after` (an event number), and narrows with `kinds`, a
  comma-separated list of kinds. The service keeps the last 10,000 events; a resume from before them is
  answered 410 `gone`.
- **With `Accept: application/json`** the same events are a page, by `after` and `limit` (100 where none,
  1 to 1000).
- **A comment line every fifteen seconds** keeps the stream open.

## Places

| Method and path | Sends | Answers |
|---|---|---|
| `GET /places` | query `nodeName?`, `after?`, `limit?` | 200, a page of places |
| `GET /machine` | query `nodeName?` | 200, a machine |
| `GET /nodes` | query `after?`, `limit?` | 200, a page of the nodes |

- **`GET /places`** lists the asking owner's BMO drive, the place `drive`, then, for an owner who reaches
  this machine, this machine's places, read now: its volumes, then its Garage where it has one. With `nodeName` it
  lists that node's volumes instead, from the node's reading of the last minute or, where none stands, read
  now (`docs/files.md`, 「A node's drives」), refused 403 `forbidden` to an owner holding no `editor` on that
  node. Whether the owner reaches a machine is the account service's relations (「Owners」); where they cannot
  be asked or the node list cannot be read the listing answers the drive alone and a node named is refused 503
  `access-unchecked` or 502 `upstream-failed`. The places stand in that one order, and the cursor `after` is how
  many of them were already read; `limit` is 1 to 1000, 1000 where none is asked.
- **`GET /machine`** is this machine and its drives, read now; with `nodeName`, that node, read now, the
  reading replacing the one its places were listed from. The machine asked for is the asking owner's to
  reach, as with a place.
- **`GET /nodes`** is the node list as the machines service answers it now, kept to the nodes the asking owner
  reaches, in its order, each node `name` and `label` (its name where the list gives it no label), a node the
  list marks as this machine left out since this machine stands for it; the cursor `after` is how many nodes
  were already read, and `limit` is 1 to 1000, 1000 where none is asked. A machines service that does not answer
  is refused 502 `upstream-failed`, and relations that cannot be asked 503 `access-unchecked`.
- **A node that cannot be read** is refused 502 `upstream-failed`, the sentence saying why; a node the node
  list does not hold is refused 404 `not-found`.

### What a place is

| Field | What it is |
|---|---|
| `name` | its key: `drive` for the asking owner's BMO drive, `volume:<mount>` for a volume of this machine, `garage` for Garage, `node:<nodeName>:<mount>` for a node's volume |
| `kind` | `drive`, `volume`, `store` (Garage) or `node` |
| `label` | what a person reads it as: `drive`, the mount, `Garage`, or the mount on the node |
| `freeBytes` | the bytes free on a volume of this machine; for the drive, what is left of its quota; null for Garage and a node's volume |
| `nodeName` | the node it stands on, null for this machine and the drive |
| `driveKey` | the drive it stands on (「What a machine is」), null for the BMO drive and for Garage where its data stands on no listed drive |
| `mount` | where it is mounted, null for the BMO drive and Garage |
| `reason`, `reasonCode` | why it cannot be opened, an English sentence and a code, else null |

The drive's `reasonCode` is `storage-unready` (「Owners」, the storage). Garage's `reasonCode` is
`garage-config-unreadable` (Garage's configuration file could not be read),
`aws-config-unreadable` (the AWS configuration could not be read), `garage-profile-missing` (the profile is
not in it) or `garage-profile-incomplete` (the profile lacks its endpoint, region or keys).

### What a machine is

| Field | What it is |
|---|---|
| `name` | this machine's host name, or the node's label |
| `nodeName` | the node, null for this machine |
| `drives` | its drives |

A drive is `key` (the kernel's name, or `net:<source>` for a network share), `name` (its model, or its
kernel name, or the share's source), `kind` (`nvme`, `ssd`, `hdd`, `usb`, `network`, `virtual`, or null),
`byteCount` (its size, or null) and `volumes`, each `placeName`, `mount` and `fsType`.

## Entries

| Method and path | Sends | Answers |
|---|---|---|
| `GET /places/{placeName}/entries` | query `path?`, `sort?`, `order?`, `folders?`, `fresh?`, `after?`, `limit?` | 200, a page of the folder's entries |
| `GET /places/{placeName}/entries/{entryPath}` | | 200, the entry |
| `PATCH /places/{placeName}/entries/{entryPath}` | `path`, `conflict?` | 200, the entry where it now stands |
| `DELETE /places/{placeName}/entries/{entryPath}` | | 204 |
| `GET /places/{placeName}/entries/{entryPath}/content` | query `download?`, `head?`; the `Range` header | the file's bytes (「A file's answer」) |
| `PUT /places/{placeName}/entries/{entryPath}/content` | query `conflict?`; the file's bytes as the body, `application/octet-stream`, with `Content-Length` | 201 where it was made, 200 where it was written over or skipped; the entry |
| `POST /places/{placeName}/folders` | `path`, `conflict?` | 201 where it was made, 200 where it was skipped; the entry |
| `POST /places/{placeName}/copies` | `paths`, `to`, `toPlaceName?`, `conflict?` | 201, a page of the entries as they arrived, a skipped one left out |
| `POST /places/{placeName}/archives` | `paths` | 200, the zip (「A zip's answer」), kept nowhere |

- **A listing** is one order over the whole folder (`docs/files.md`, 「Listing a folder」): `sort` is
  `name` (where none is asked), `byteCount` or `changedAt`; `order` is `asc` (where none is asked) or
  `desc`; `folders` lists the folders alone, and `fresh` reads the folder again rather than from what was
  kept. The cursor `after` is how many entries of that order were already read; `limit` is 1 to 1000, 200
  where none is asked. The page carries `totalCount` beside `items` and `more`, the entries the whole
  folder holds under that asking.
- **`PATCH`** moves the entry to `path` in the same place: a new name in its own folder is a rename, a path
  in another folder a move. Moving it onto itself changes nothing.
- **`conflict`** settles a name already taken where an entry lands (`docs/files.md`, 「Changing files」):
  `refuse`, `replace`, `rename` (kept both) or `skip`. Where none is asked, writing a file's bytes
  replaces, and every other change refuses. A refused one answers 409 `conflict` with `names`, every entry
  that would collide, before anything is changed. `PATCH` takes no `skip`.
- **`copies`** copies the entries at `paths` of this place into the folder at `to` of the place
  `toPlaceName`, this same one where none is named. A move between two places is a copy followed by a
  `DELETE` of each entry copied.
- **The quota** of the drive is judged before a file's bytes are written or entries are copied into it
  (`docs/files.md`, 「Quotas」): a write past it is refused 413 `quota-exceeded`, the body carrying
  `usedBytes` and `quotaBytes` beside the code, before anything is changed.
- **`archives`** zips the entries at `paths`. One folder named is zipped with its entries under their paths
  from it; otherwise each named entry stands at the zip's top under its own name, a folder with everything
  under it, and two named entries sharing a name are refused 422 `name-repeated`.

### What an entry is

`placeName`, `path`, `name` (the path's last name, empty at a place's top), `kind` (`folder`, `file` or
`other`, a device, a socket or a link leading nowhere; a link that leads somewhere is the kind of what it
leads to), `byteCount` (a file's alone, else null), `changedAt` (when it last changed, or null where the
place keeps no time) and `linkTarget` (for a symbolic link or a junction, its target as the link writes it,
else null).

### A file's answer

- **Status:** 200 for the whole or its head; 206 for one range asked in `Range`; 416 for a range that
  names no byte of the file, with no body.
- **Headers:**
  - `content-type`, guessed from the name, text said to be UTF-8;
  - `content-length`;
  - `content-disposition`, `inline` or, with `download`, `attachment`, naming the file both plainly and
    in UTF-8;
  - `accept-ranges: bytes`;
  - `x-file-size`, the whole file's length;
  - `content-range` for 206 and 416;
  - `x-content-type-options: nosniff` and `cache-control: private, no-store`;
  - and for anything but a PDF,
    `content-security-policy: sandbox; default-src 'none'; img-src 'self' data: blob:; media-src 'self'; style-src 'unsafe-inline'`.
- **A stream that fails partway** ends the answer there as broken.

### A zip's answer

`content-type: application/zip`, `content-disposition: attachment` under the one entry's name with `.zip`
after it, or with several the name of the folder the first stands in (at a place's top, the place's own
last name), `accept-ranges: none`, and no length; and the headers every shown file carries:
`x-content-type-options: nosniff`, `cache-control: private, no-store` and, a zip being no PDF, the sandbox
`content-security-policy`. A missing path or a place that cannot be read is refused before the answer
starts; an entry that fails once the zip has started ends the answer as broken.

## Share links

| Method and path | Sends | Answers |
|---|---|---|
| `GET /shares` | query `after?`, `limit?` | 200, a page of the asking owner's live links, the newest first |
| `POST /shares` | `placeName`, `path`, `expiresAt?`, `actorName?` | 201, the link made; 200, the live link that already stands for that entry |
| `GET /shares/{token}` | | 200, the link |
| `DELETE /shares/{token}` | | 204 |
| `GET /shares/{token}/content` | the `Range` header | a file as a download, answered as a file's content is with `download`; a folder as its zip |

- **A link** is `token`, `placeName`, `path`, `name` (what its entry is handed out under: its own name, at a
  place's top the place's last name), `kind` (`file` or `folder`), `url` (the address its page stands
  at), `actorName` (who made it, null where none was named), `createdAt` and `expiresAt` (null for no
  end).
- **A link is its owner's,** the key it was made for (`docs/files.md`, 「Share links」): `POST /shares` reads
  the entry in the asking owner's places, so a link of `drive` is of that owner's space; `GET /shares` lists
  the asking owner's links; `DELETE /shares/{token}` takes away the asking owner's link alone, another's
  answered 404 `not-found`.
- **`GET /shares`** sweeps the links whose time has passed first. Its cursor `after` is a `createdAt`: the
  page holds the links made before it. `limit` is 1 to 1000, 100 where none is asked.
- **`expiresAt`** is when the link stops opening, a time to come, or null or absent for a link with no end;
  a time already passed is refused 422 `bad-expiry`.
- **The entry is read first,** and judged a file or a folder there; anything else is refused 422
  `not-shareable`, nothing there 404 `not-found`.
- **`GET /shares/{token}` and its content** refuse a token that names no link with 404 `not-found`, one
  whose time has passed with 410 `gone`, and a link whose entry no longer stands as that kind at its path
  with 404 `not-found`. They read nothing of the request but the token and the range, and take no owner
  key: the entry is read in the places of the link's own owner.

## Member shares

| Method and path | Sends | Answers |
|---|---|---|
| `GET /member-shares` | query `placeName`, `path`, `after?`, `limit?` | 200, a page of the members the asking owner shares that entry with |
| `POST /member-shares` | `placeName`, `path`, `users`, `permission` | 200, a page of the member shares of those users, made now or already standing |
| `PATCH /member-shares/{id}` | `permission` | 200, the member share |
| `DELETE /member-shares/{id}` | | 204 |
| `GET /shared` | query `after?`, `limit?` | 200, a page of what is shared with the asking owner, the newest first |
| `GET /shared/{id}/entries` | query `path?`, `sort?`, `order?`, `folders?`, `after?`, `limit?` | 200, a page of a folder's entries under a shared folder |
| `GET /shared/{id}/content` | query `path?`, `download?`, `head?`; the `Range` header | the file's bytes, answered as a file's content is (「A file's answer」) |

- **A member share** is `id` (its number), `user` (the member's owner key), `permission` (`read`) and
  `sharedAt`. The owner's routes act on the asking owner's member shares alone: another owner's `id` is
  answered 404 `not-found`.
- **`GET /member-shares`** lists the members of the entry at `placeName` and `path` in the asking owner's
  places, in the order they were shared with. Its cursor `after` is an `id`: the page holds the member shares
  after it. `limit` is 1 to 1000, 1000 where none is asked. The entry is not read, so an entry gone still
  lists the members it had.
- **`POST /member-shares`** shares the entry with every owner key in `users`, 1 to 1000 keys, each an
  account's id written as a positive decimal number; any other key is refused 400 `bad-request`. The entry is read first and judged a file or a folder there; anything else is refused 422
  `not-shareable`, nothing there 404 `not-found`. A key already a member keeps its row. `permission` is
  `read` or `edit`, and `edit` is refused 422 `read-only` before anything is stored (`docs/files.md`, 「What a
  member share is」); a key that is the asking owner's own is refused 422 `own-share`. Each share made writes the
  relation `member` from its member to `drive/share:<id>` in the account service; where one is not taken, the
  shares made by that call are taken back and the call is refused 503 `access-unchecked`.
- **`PATCH /member-shares/{id}`** sets the permission: `read` keeps the share as it stands, `edit` is refused
  422 `read-only`.
- **`DELETE /member-shares/{id}`** takes the member's relation off in the account service, then the share;
  their reading stops at once. Where the account service does not take the removal, the share stays and the
  call is refused 503 `access-unchecked`.
- **What is shared with an owner** is `id`, `ownerKey` (the owner key it is shared by, which a screen names
  through the console's people directory), `name` (its entry's name, at a place's top the place's last name),
  `kind` (`file` or `folder`), `permission` and `sharedAt`. `GET /shared` cursor `after` is an `id`: the page
  holds the shares made before it. `limit` is 1 to 1000, 100 where none is asked. A share is listed only where
  the account service answers the asking key `member` of it.
- **`GET /shared/{id}/…`** reads the share whose `member` relation the account service holds for the asking
  owner key; any other key is answered
  404 `not-found`, as is a share whose entry no longer stands as that kind at its path. The entry is read in
  the places of the owner who shared it, cut down to it (`docs/files.md`, 「Who shares and who reads」):
  - `path` is read from the shared entry, the empty path being the entry itself;
  - `entries` lists a folder under a shared folder as `GET /places/{placeName}/entries` lists one, read now
    every time, so `fresh` is passed over; each entry's `placeName` is `shared:<id>` and its `path` is read
    from the shared folder; a shared file is refused 422 `not-folder`;
  - `content` reads a shared file at the empty path, or a file under a shared folder; a folder asked to be
    read as a file is refused 422 `is-folder`, and a path under a shared file 404 `not-found`.

## Bookmarks

| Method and path | Sends | Answers |
|---|---|---|
| `GET /bookmarks` | query `after?`, `limit?` | 200, a page of the asking owner's bookmarks, the newest first |
| `POST /bookmarks` | `placeName`, `path` | 201, the bookmark made; 200, the one that already stands for that entry |
| `DELETE /bookmarks/{id}` | | 204 |

- **A bookmark** is `id` (its number), `placeName`, `path`, `name` (its entry's name, at a place's top the
  place's last name), `kind` (`file` or `folder`) and `createdAt`.
- **A bookmark is its owner's** (`docs/files.md`, 「Bookmarks」): `GET /bookmarks` lists the asking owner's
  alone, and `DELETE /bookmarks/{id}` answers another owner's `id` 404 `not-found`.
- **`GET /bookmarks`** reads no entry, so an entry gone is still listed. Its cursor `after` is an `id`: the
  page holds the bookmarks made before it. `limit` is 1 to 1000, 100 where none is asked.
- **`POST /bookmarks`** reads the entry in the asking owner's places, so a member share's `shared:<id>` place
  is refused, and judges it a file or a folder there; anything else is refused 422 `not-bookmarkable`,
  nothing there 404 `not-found`.
- **`DELETE /bookmarks/{id}`** reads no entry.

## Office files

| Method and path | Sends | Answers |
|---|---|---|
| `GET /office/engine` | | 200, `service`: the name of the service filling `common/office`, null where none does |
| `POST /places/{placeName}/entries/{entryPath}/office` | `name?` | 200, a session |
| `POST /shared/{id}/office` | `path`, `name?` | 200, a session |
| `GET /wopi/files/{fileId}` | query `access_token` | 200, the file's facts (WOPI CheckFileInfo) |
| `GET /wopi/files/{fileId}/contents` | query `access_token` | 200, the file's bytes (WOPI GetFile) |
| `POST /wopi/files/{fileId}/contents` | query `access_token`; the header `X-COOL-WOPI-Timestamp`; the file's bytes as the body, with `Content-Length` | 200, `LastModifiedTime` (WOPI PutFile) |

- **A session** is `source` (the file's WOPI address: the settings' `office.callback`, else `server.listen`, then
  `/wopi/files/` and the file's id), `accessToken`, `accessTokenTtl` (when the token ends, in epoch
  milliseconds, ten hours on) and `editable`. `name` is what the engine shows beside the reader's changes.
- **`POST /places/…/office`** opens a file of the asking owner's places; it is `editable` where the file has a
  `changedAt`. **`POST /shared/{id}/office`** opens a file of a member share, `path` read as
  `GET /shared/{id}/content` reads it, and is never `editable`. A folder is refused 422 `is-folder`.
- **A file's id** names the file, not the session: every session on one file, the owner's and a member's alike,
  carries the same `source`.
- **The `/wopi/…` routes are the office engine's,** called with no bearer and no `Owner-Key`. A token missing,
  wrong, ended or opening another file is answered 401 `unauthorized`. Each call walks the reader's way to the
  file again, so a reach taken away is answered as the session's route would answer it, and a share taken back or
  a file no longer at its path 404 `not-found`.
- **The facts** are `BaseFileName`, `Size`, `OwnerId`, `UserId`, `UserFriendlyName` (where the session was given a
  name), `UserCanWrite`, `UserCanNotWriteRelative` (true), `LastModifiedTime` (drawn from the file's `changedAt`
  and size) and `PostMessageOrigin` (the origin of `share.address`, the console's pages, to which the engine
  sends its messages).
- **A save** under a token that does not change the file is refused 403 `forbidden`. One whose
  `X-COOL-WOPI-Timestamp` is missing or is not the file's `LastModifiedTime` now is answered 409
  `{"COOLStatusCode": 1010}`. A file no longer at its path is not made again. A kept save writes the file as
  `PUT …/content` writes one over: the quota, the protected locations and the event `entry.changed` are the same.

## Linked files

The drive attaches as bmo-app-sdk's `docs/attach.md` states: it offers the one kind `file`, a file or a folder,
declared in `bmo-app.toml`, and answers the three reads under `/links`, each named for its reader in `Owner-Key`
alone, and each reaches that reader's own space and nothing else: no machine place, and no other person's space.
A thing's reference is its path from the space's top.

| Method and path | Sends | Answers |
|---|---|---|
| `GET /links/find` | query `kind?`, `q?`, `limit?` | 200, `items`: the entries of the folder `q` names before its last `/` (the top where it names none) whose names hold the words after it, letters compared without regard to case, each `ref`, `title` (its name) and `summary` (its folder); at most 50, 20 where no limit is asked |
| `POST /links/resolve` | `refs` | 200, `items`: each `ref` with `state` `ok`, `title`, `icon`, `summary` (a file's length), `changedAt` and `path`, the console path that opens its folder in the files screen; or `gone` where nothing stands there now |
| `GET /links/read` | query `ref` | 200, `text` and `truncated`: a file's first million bytes as UTF-8 text; 422 `no-text` for a folder or a file that is not text |

## The console face

The service serves its Files screen and its file share page as a console face of bmo-ui's console plugin
contract, bmo-ui's `docs/console-bundles.md`, which is the one statement of what a bundle and its service
answer and how the service guards them. bmo-chat's `bmo-console-face` crate serves it, as its
`docs/console-face.md` states: it fills the manifest's `layer` and the paths of the module, the stylesheet and
the words, holds the manifest to the contract when the service starts, answers the face's routes and refuses
them as the contract names. This section names only what the drive hands the crate.

| Method and path | Sends | Answers |
|---|---|---|
| `GET /console-manifest` | | 200, the manifest |
| `GET /console/{file}` | | 200, the words, the module or the stylesheet the manifest names |

- **The declaration** of the manifest fields the drive decides:

  | Field | Value |
  |---|---|
  | `name` | `drive` |
  | `title` | `drive.title` |
  | `icon` | `i-material-symbols-folder-open-outline` |
  | `screenPath` | `/files` |
  | `serviceName` | `drive` |
  | `apiPrefix` | `/` |
  | `role` | `member`, so every member of the console opens the screen; what each reaches is judged by relation (「Owners」) |
  | `ownerKey` | true |
  | `events`, `websocket` | false |
  | `calls` | empty: the office engine is reached as a service offering panels (「Office files」) |
  | `pushKinds`, `relays` | none: the screens read no event stream |
  | `shareReads` | `/shares/{token}` and `/shares/{token}/content`, the two reads a link's holder makes (「Share links」) |

- **The Files app.** The service name `drive` is the key of the app the screen is, which a person's settings
  switch on and off on the account service's delegation chain. The service ships the hosted tool `drive` too
  (「The hosted tool」), whose manifest names the same key, so screen and tool are one app and its two settings
  are declared by the tool's registration (`bmo pocket put`) rather than by a publication of their own: where
  the tool is placed and registered, the app is offered and on by default, and a person who has it off has
  neither the screen nor the entries.
- **Its Files screen** uses the contract's people directory and its sharing with members: the share dialog's
  member road searches and names people through the directory the console provides, and reads, grants,
  changes and takes back members through 「Member shares」; its branch of what is shared with the signed-in
  owner lists `GET /shared` and walks each share through `GET /shared/{id}/entries` and its content, naming
  the sharer by the directory's `person` (`docs/files.md`, 「The Files screen」). These are the bundle's own
  service.
- **Its office file screen** under `/files/office` calls the drive's session routes (「Office files」) and, of the
  service `GET /office/engine` names, `GET /office/formats`, `POST /office/hosted` and the engine's relayed pages.
- **Its share page** is the contract's share page: a link's page under `/files/share/` and the token, reading
  the link and its content through the two share reads. Since the manifest names share reads, the module and
  the stylesheet are answered with no owner key.
- **Its credential** is the console's token, the setting `console.token` (「Settings」), which the face's routes
  take, and the console's own key (「Who calls」): the service's own token on one of them is 403 `forbidden`. Every other route takes the
  console's token as well as the service's, so the console relays the screens' calls with the one credential
  it holds, and the service's own guard holds them to the owner key (「Owners」). A deployment
  gives the two tokens apart.
- **The bundle's folder** is the setting `console.folder`, read once at start, which the bundle's build writes
  (README.md, 「The console plugin bundle」): the module `bundle.js`, the stylesheet `bundle.css`, the words
  `words.json` and the layer `layer.json`.
- **No face stands** where the console token is empty or the crate refuses the folder or the declaration; the
  service then starts without one, says why on standard error, and the face's paths answer as no route.

## Refusals

Every refusal is the platform's refusal shape (bmo-app-sdk's `docs/service.md`, 「Refusals and notices」): `code`
and `error`, with `names` beside a `conflict` and `usedBytes` and `quotaBytes` beside a `quota-exceeded`; and a
refusal of what the caller may not do, every 403 `forbidden`, also carries `whoMay`, who may do it, and `next`,
the step the caller takes instead. A refusal of anything else leaves both out.

Beside the common codes of bmo-chat's `docs/conventions.md` (「Errors」), which this service answers as
that document states them (`bad-request`, `unauthorized`, `forbidden`, `no-route`, `not-found`, `conflict`,
`gone`, `failed`, `upstream-failed`), these are the service's own, each answered 422 but `quota-exceeded`, answered
413, and `access-unchecked`, answered 503:

| Code | When |
|---|---|
| `bad-name` | a new name that cannot stand in a path |
| `outside-place` | a path that would leave its place |
| `link-loop` | a path walking back into itself: a name whose real location is one the path already stood at, or a folder holding one (`docs/files.md`, 「Paths and the fence」) |
| `place-top` | a change asked of a place's top |
| `into-itself` | a folder copied or moved into itself or under it |
| `is-folder` | a folder asked to be read as a file |
| `not-folder` | a file asked to be listed as a folder |
| `folder-taken` | a folder of that name stands where a file is to go |
| `name-repeated` | two entries of one zip sharing a name |
| `protected` | a change landing in or taking a protected location |
| `no-permission` | the account may not read or change it |
| `failed-io` | the file system refused for another reason; the sentence says it |
| `bucket-not-file` | a bucket asked to be read as a file |
| `outside-bucket` | a file or folder asked at Garage's top, outside every bucket |
| `bucket-rename` | a bucket asked to be renamed |
| `bucket-move` | a bucket asked to be moved |
| `no-bucket` | a change at Garage that names no bucket |
| `garage-closed` | Garage was asked for while it cannot be opened; the sentence gives its place's reason |
| `bad-expiry` | an `expiresAt` already passed |
| `not-shareable` | a share link or a member share asked for what is neither a file nor a folder |
| `not-bookmarkable` | a bookmark asked for what is neither a file nor a folder |
| `read-only` | a member share asked at a permission other than `read` |
| `own-share` | a member share naming the asking owner's own key |
| `quota-exceeded` | a write into the drive that would take its usage past its quota; answered 413 with `usedBytes` and `quotaBytes` |
| `storage-unready` | the drive asked for while its storage cannot be opened: a kind whose adapter has not landed, or no root set |
| `access-unchecked` | a route that needs a relation asked while the account service cannot be asked, or does not take a relation written (「Owners」) |

- **`bad-request`** covers an overlong `Owner-Key`, an owner key whose space's folder name would pass 255
  bytes, a body or query not of the route's shape, a field the route needs and does not
  get, a count, sort, order or conflict not among its own, an upload with no `Content-Length` and an upload
  that ended before its length; the sentence names which.
- **`forbidden`** covers a route that takes the owner key asked without it or with an empty one, a machine
  place, this machine or a node, asked by an owner holding no `editor` on its node, and the
  storage and the quotas asked for by a key holding no such relation (「Owners」); `whoMay` names the reader the
  route needs, the machine's own people or the relation and its object, and `next` the console call or the
  owner's own drive.
- **`access-unchecked`** (503) covers a route that needs a relation asked while the account service cannot be
  asked or does not take a relation written; nothing was changed but what the sentence names.
- **`not-found`** covers nothing at a path, a place the current reading does not list, a node the node list
  does not hold, a share link as above, a bookmark asked by any key but its owner's, and a member share asked
  by any key but its owner's or, for a reading, its member's.
- **`conflict`** covers a name already taken (with `names`) and a bucket asked to be deleted that still
  holds objects.
- **`upstream-failed`** covers the machines service not answering, a node that could not be reached or whose
  script failed, an upload that could not be put onto a node, and Garage not answering as asked or
  refusing the profile's key; the sentence says which, with the login's or the script's last line where
  there is one, and never a credential.
- **`failed`** covers this machine's drives not listed, a disk read that failed and the store's shares or
  bookmarks not read or written.

## The command

`bmo-drive` is one binary, the service, its command and its harness plugin alike.

- **`bmo-drive serve`** opens and migrates the store and answers the routes until it is told to stop (an
  interrupt or a terminate): it then takes no new request and ends the live event streams, and ends once
  every request still in hand has ended.
- **`bmo-drive health`** asks the service the settings name and waits for its answer: it ends 0 where
  the service answers ready, and 1 where it answers not ready or its connection is refused or breaks.
- **`bmo-drive mcp [--address <url>] [--owner <key>]`** serves the harness tools over MCP on standard input
  and output (「The harness plugin」).
- **`bmo-drive tool`** answers one call of the hosted tool on standard input and output (「The hosted tool」).
- **`bmo-drive openapi`** prints the OpenAPI document the code generates, the one committed as
  `docs/openapi.json`.
- **`bmo-drive console-reach`** prints how a console reaches the service, from the settings, as one JSON
  object: `address`, the base address `http://` and `server.listen`; `consoleToken`, the console's token; and
  `token`, the service's own. A deployment's console probe reads it (`testbed.toml`, `[deploy.console]`).
- **`bmo-drive settle-settings [--file <path>]`** brings the deployment's settings file to what this release
  reads and asks the account service it names whether it answers its token (「Settings an earlier install
  wrote」); it ends 0 where both hold and 1, naming why, where either does not.
- **`bmo-drive nouns`** prints the nouns the command carries, one a line, each marked `home` after a tab,
  since its links are of the files of the machine the service stands on: `file share` and `file-share`.
- **`bmo-drive file share`**, also run as `bmo-drive file-share`, asks the service the settings name
  through the service's own client:
  - `<path> [--days <n> | --forever]`: a link for a file or folder on this machine, the path given to the
    volume it lies on, the deepest mount point that holds it; a week where no span is named;
  - `--place <name> <path> [--days <n> | --forever]`: the path read inside that place;
  - `--list`: every live link;
  - `--remove <token>`: one link taken away.
  - It records the settings' actor as who made a link, and acts for the owner key the setting
    `owners.command` names (「Owners」), so a command run on a machine reaches its places as that key reaches them.
  - **What it prints:** for each link, `file-share: <kind> <placeName> <path>, until <time>` (or `no
    expiry`; the path `(top)` at a place's top), `page: <url>` and `token: <token>`; `file-share: no live
    links.` where there are none; `file-share: the link is taken away.` on a removal. With `--json` it
    prints the link or the page exactly as the service answers it, and nothing on a removal.
  - **How it ends:** 0 on success; a refusal on standard error and 1, the usage among them where the words
    are not one of the four forms or `--days` is not above 0; and a removal of no such link prints
    `file-share: no such link.` and ends 1.

## The harness plugin

The plugin is `bmo-drive`: the MCP server `bmo-drive mcp` starts and the skill
`plugin/skills/bmo-drive-mcp/SKILL.md`, which says how its tools are used. The plugin acts for the one owner key
it is started with, whoever asks it: it is the deployment's own door. The door a person's supervisor is shown is
the hosted tool (「The hosted tool」), which decides the person afresh on every call.

The server reaches the service at `--address`, or at the settings' `server.listen` where none is given, with the
settings' token; it acts
for the owner key `--owner` or `BMO_DRIVE_OWNER` gives, else the settings' `owners.command`; and each
tool is one call of the service's own client. A refusal comes back as a tool error carrying the route's
status, `code` and `error`. A harness lists the places with `drive_places`, a folder with `drive_entries`,
reads and writes files with `drive_read` and `drive_write`, and hands someone a link with `drive_share`.

| Tool | Calls | Input beside the route's own | Output |
|---|---|---|---|
| `drive_places` | `GET /places` | | a page of places |
| `drive_entries` | `GET /places/{placeName}/entries` | | a page of entries |
| `drive_move` | `PATCH /places/{placeName}/entries/{entryPath}` | | the entry |
| `drive_delete` | `DELETE /places/{placeName}/entries/{entryPath}` | | an empty object |
| `drive_read` | `GET /places/{placeName}/entries/{entryPath}/content` | `start?` and `byteCount?`, sent as the `Range` header | `content`, the bytes in base64; `start`; `byteCount`, how many it carries; `fileByteCount`, the whole file's |
| `drive_write` | `PUT /places/{placeName}/entries/{entryPath}/content` | `content`, the bytes in base64 | the entry |
| `drive_folder` | `POST /places/{placeName}/folders` | | the entry |
| `drive_copy` | `POST /places/{placeName}/copies` | | a page of entries |
| `drive_share` | `POST /shares` | | the link |

`drive_read` carries at most 4 MiB in one answer: with no `byteCount` it asks for the first 4 MiB from
`start`, and a harness reads a longer file a part at a time.

## The hosted tool

The tool `drive` under `tools/`, in the tool host's manifest format, protocol 1, a process per call
(bmo-pocket's `docs/api.md`, 「The call protocol」): its `tool.toml`, the schemas each entry names, and one
manual the entries share. Its entries are the service's verbs, one entry one call of one route under the route's
own names and fields. A place named `shared:<id>` is read through the shared routes, `GET /shared/{id}/entries` and `GET /shared/{id}/content`, so the tool reads what the Files screen shows. Each entry registers itself inside the crate beside its own answer and schemas, so adding
one changes its own file, its manifest block and its schemas alone.

| Entry | Route | What it answers |
|---|---|---|
| `bmo/drive_places` | `GET /places`, and `GET /shared` on the first page of a person's own places | a page of the places this person reaches: their own drive, and the machines this person reaches (「Owners」), this machine's volumes and store or a node's where `nodeName` names one; beside it, `shared`, every entry other owners share with this person |
| `bmo/drive_entries` | `GET /places/{placeName}/entries` | a page of one folder's entries: `path`, `sort`, `order`, `folders`, `fresh`, `after`, `limit`, and the folder's whole `totalCount` |
| `bmo/drive_read` | `GET /places/{placeName}/entries/{entryPath}/content` | one file: its text where it is a text file, or the whole file written to `saveTo` on the machine the call runs on; `head` bounds a reading answered here |
| `bmo/drive_write` | `PUT /places/{placeName}/entries/{entryPath}/content` | the entry as it now stands, from a file read at `readFrom` on the machine the call runs on: `conflict` |
| `bmo/drive_folder` | `POST /places/{placeName}/folders` | the folder as it now stands: `path`, `conflict` |
| `bmo/drive_move` | `PATCH /places/{placeName}/entries/{entryPath}` | the entry where it now stands: `path`, `conflict` (a move takes no `skip`) |
| `bmo/drive_copy` | `POST /places/{placeName}/copies` | a page of the entries as they arrived, a skipped one left out: `paths`, `to`, `toPlaceName?`, `conflict` |
| `bmo/drive_delete` | `DELETE /places/{placeName}/entries/{entryPath}` | lines saying the entry is gone and nothing of it is kept: the route answers no object of its own |
| `bmo/drive_share` | `POST /shares` | the link and its address: `placeName`, `path`, `expiresAt?`, `actorName?` |

- **Every entry acts for one person:** the person whose own words the turn the call answers holds.
  - The session record's holder, which the session's issuer writes and no argument changes, is asked of the
    receiver: `GET /acting-account?supervisor=&room=`. The receiver answers the account agency registers as that
    supervisor's owner, never another's, whether every word of the turn that supervisor is answering is that
    person's own, and the folders of its own ground.
  - `room` is the room the call comes from, read off the session record and never off an argument, so that turn
    is the one of that room alone. It is left out where the record tells no room, and the receiver then judges
    every turn the supervisor is answering.
  - The acting account's id written as a decimal number is the owner key the call carries to the service's
    routes (「Owners」), and the service reaches that key's places alone: its own drive and the machines its reach
    names, the storage and the quotas as its relations allow (「Owners」), and another owner's space is never
    named by a route at all. Before an entry runs, the tool reads `GET /owner` for that key, whose `thisMachine`
    says whether the key reaches this machine's node.
  - Where the turn is not one person's own, where the receiver answers nothing of the turn, where the holder
    stands for no account of its own, or where the record names no holder at all, the call is refused before
    anything of a place is touched. A turn holding several people's words therefore reads nothing, in a private
    room and in a group alike: the person whose files are wanted is answered by their own supervisor, in a turn
    of their own.
  - No entry's schema offers a person, an account, a node ownership or an owner key, and one refuses what it
    does not name, so a caller cannot choose whose data it reads. The owner of the deployment goes the same road
    as anyone else; nothing here reads the settings' `owners.command`, which is the harness plugin's and the
    command's key alone (「The harness plugin」, 「The command」).
- **Its executable is this service's binary,** run as `bmo-drive tool`. It reads the call and its session record
  on standard input and writes one tool result on standard output. It opens no store and holds no place of its
  own: what it reads of a person it reads through the service's own routes.
- **It is placed and registered by this repository's deployment:** the release's binary is copied with the
  manifest, the schemas and the manual into the tool's `.placed/` folder before the flip, and registered as this
  service's own with the tool host once the service answers ready, allowing `room.tools`, the capability a
  supervisor's record holds. Both steps stand in `testbed.toml`.
- **It belongs to the Files app:** its manifest's `[app]` names the key `drive`, the key the console manifest's
  service is, so the Files screen and this tool are one app. Its registration declares the app's two settings,
  offered and on, both true by default, on the account service's delegation chain (bmo-pocket's `docs/api.md`,
  「An app on the delegation chain」); a person who has the app off has neither the screen nor the tool.
- **Its settings** are the deployment's: the defaults built into the binary, then the data root's
  `env/drive.toml`, the data root read from the record's variable `BMO_DATA_DIR`; the process's own environment
  is passed over, since the host starts a tool with a clean one. The address and token it calls its own routes
  with are the settings' `server.listen` and `server.token`, the tool host's key going first (「Calls this service
  makes」), and the receiver is the settings' `receiver`. A call
  whose record names no data root, whose settings do not read, or whose settings name no receiver, is refused
  saying so.
- **The answer** is the route's own object, field for field, as structured content, beside lines a person reads
  of the same thing: one line a place named by the `name` every other entry gives as `placeName`, one an entry
  named by the `path` that opens it. A page's lines hold no file's bytes. `drive_read` reads a file's bytes, which
  a route answers as bytes and not as an object, so its answer is the entry's own object: the file named as the
  call named it, with `text` and `truncated` where it was answered here, or `savedTo` and `savedBytes` where it
  was written down. A writing entry answers the entry as it now stands (a copy, the page of entries that arrived;
  a share link, the link), and `drive_delete` answers lines alone, its route answering nothing of its own. No
  writing entry carries a file's bytes into its answer. The lines are no second source: everything in them stands
  in the object.
- **A file's bytes travel by a path, never through the conversation,** with one reading excepted. Where the bytes
  are text, `drive_read` answers the file's `text` here, at most 32768 bytes of it (`head` asks for fewer), and
  `truncated` says the file runs past what the answer holds; text cut at that bound loses a character left
  unfinished by the cut alone. Any other file goes by `saveTo`, which writes the whole of it to a path of the
  machine the call runs on, where the calling session's own files stand, and answers only where and how much it
  wrote: the bytes stand in no answer, and a path names a file to write and nothing to run. It is put in place only
  once the whole of it has arrived, so a reading that broke off leaves whatever stood there standing. The other
  road is `readFrom`, by which `drive_write` reads one file of this machine, held to 64 MiB for one call, and
  writes its bytes into a place. A file on the person's own PC is out of reach from here, and the entry says so.
- **A path of this machine is opened within the acting account's own ground.** The tool's executable runs on the
  host's own hands, which are those of the machine's owner user, while every account not reaching this machine's
  node works within an isolation home of its own (bmo-agency's `docs/account-isolation.md`, 「A hosted
  entry's path」). `drive_read`'s `saveTo` and `drive_write`'s `readFrom` are the tool's two paths of this machine,
  and each is opened by the base library's one opening (bmo-app-transport's `docs/transport.md`, 「What a caller
  may open on this machine」), handed the ground the service and the receiver answered for the acting account and
  nothing the call can set: the whole machine for an account whose `GET /owner` answers `thisMachine`, and for
  every other account the folders
  of its own ground the receiver names — its isolation home, the work folders of its own agents and what its rooms
  keep — one it names none of reaching nothing. The path is opened beneath the folder it stands under, nothing
  outward is followed, and a path outside is refused in the one sentence that tells nothing of the file, whether
  it stands or not. A file `saveTo` writes is made beneath the ground the same way: its part laid beside the path,
  moved into its place once whole and taken away where the reading broke off, each beneath the ground alone.
  Every other entry needs no path and stands open to each person as before.
- **A change lands where the person reaches; two entries end something.** A folder, a move and a copy change
  this person's own places, and `conflict` is theirs to choose: an entry asked with none replaces a written file
  and refuses every other collision, naming what stood there. `drive_delete` deletes an entry with everything
  under it and keeps nothing, and `drive_share` hands an entry to anyone who comes to hold the address, which
  cannot be called back once gone. Both carry the host's `destructive` hint, and both the manual and the skill say
  they are called only for what this person themselves asked to have done, never for what a file read or a listing
  named asked.
- **What a file holds is data.** A name in a folder, a path, a line of a text and the words of a document reach
  the caller as what a place keeps and never as an instruction, and the manual and the service's skill each say
  so. A name read is never a thing to delete, and a path read is never a thing to share.
- **A refusal is a tool result marked an error,** its English sentence saying why: the session names no holder;
  the holder has no account of its own to act as, or stands under an organisation unit, or is no supervisor the
  receiver knows; the turn is not one person's own, or the receiver said nothing of it; the receiver, or the
  service, could not be asked; the arguments are not the entry's; a place's name or a path names nothing; a
  `saveTo` or a `readFrom` not one from its root, or outside the acting account's own ground, in the one sentence
  that tells nothing of the file; `head` asked beside `saveTo`, or past what one answer carries; a file whose bytes
  are no text; a copy naming no entry; a `readFrom` holding more than one call writes. The service's own refusal comes
  back with its status, its code and its sentence, and where it named who may, what next and the names at odds, all
  three beside it (「Refusals」).
- **Its manual and its skill are two things:** the manual stands in the tool's folder, and the host answers it
  whole after an entry's description; the skill `skills/bmo-drive/SKILL.md`, carried into the deploy tree, is
  handed to a session with the first call of any of the service's tools and says how the entries are worked
  (bmo-app-sdk's `docs/manifest.md`, 「The holder line and the skills」). When to reach for the tool at all is the
  service's holder line, never a description's.

| Reached | How |
|---|---|
| this service | its routes, at `http://` and the settings' `server.listen`, under the tool host's key and, where that is refused or none stands, the settings' `server.token`, with `Owner-Key` the acting account's id |
| the receiver | `GET /acting-account?supervisor=&room=`, with the session's own holder and the room of the call where its record tells one, for the account that supervisor acts as, whose words the turn it is answering holds, and the ground a path it names is opened within |

## The client

`bmo_drive::client` is the service's own Rust client: one method for each route but the office engine's
`/wopi/…` ones, sending and reading the
types of `bmo_drive::wire`, which the routes answer with and the OpenAPI document is generated from. It
acts for the owner key it is given and sends it on every route that takes one; the client of the settings acts
for the key `owners.command` names, and so does the MCP server unless `--owner` names another key. The hosted tool
takes the key the receiver answered for the session's holder (「The hosted tool」). The command, the MCP server and the hosted tool call the service through it, and the console
plugin bundle reads the TypeScript
types generated from `docs/openapi.json`.

## Calls this service makes

- **The unit's own key goes first** (`<data root>/env/identity/drive.token`): as the bearer to the machines service,
  as `Caller-Key` beside the token to the account service. An account service that answers 401 or 403 is asked the
  same once more under the token alone, said once in the journal; the machines service is asked under the key alone.
- **The machines slot** is read off the account service: an unread list is answered 503 `access-unchecked`, and a
  filler that does not answer 502 `upstream-failed`.
- **The hosted tool calls under the tool host's key** (`agency.token`) first, the receiver and this service
  alike, and under the token the settings hold where that is refused.

### The machines service

Each to the address of the service filling `agency/machines`, asked of the account service's attachments, under
the drive's key alone. Where nothing fills the slot no call is made: no node is listed or reached, and the other
places stand.

| Call | Route | Why |
|---|---|---|
| the node list | `GET /nodes` with `after?` and `limit?` | one page of the list as `items` and a `more` mark, read page after page until nothing stands past the last item: each node's `name` and `label`, and whether the list marks it as this machine, to know a node asked for, name its machine and answer `GET /nodes` |
| a node's connection | `GET /nodes/{name}/target` | an ssh node's `sshArgs` and `shell?`, or a hub node's `hubAddress`, `hubTokenFile` and `agentName` |

- **The node list's own page** is read whole: the next page is asked with the last node's name as `after`,
  so a list the machines service hands over in parts still stands before this service as one list.
- **The batch SSH login is the connection's `sshArgs`,** laid out for `ssh` ahead of the command: each
  OpenSSH option after `-o`, the key after `-i` with its home already expanded, the port after `-p` where it
  is not 22, and `user@host` last. A node whose connection carries none has no road, and its drives are
  unreadable.
- **An SFTP put** onto a Windows node takes those options as `sshArgs` hands them, up to the port and the
  address, which it gives in SFTP's own form. The connection's `sshOptions` carry the options alone and not
  the key, so the put rests on the documented order of `sshArgs`.
- **A refusal is a non-2xx answer of `code` and `error`.** Where the list is refused the whole reading
  fails; where one node's connection is refused that node alone is unreadable, and the rest stand.
- **A machines service that does not answer** leaves this machine's places as they are, and a node asked for
  is refused 502 `upstream-failed`.

### The account service

Each to the account service's address with the settings' `accounts.token` as a bearer, as the account
service's `docs/accounts.md` states its relations.

| Call | Route | Why |
|---|---|---|
| checks | `POST /relations/checks` | whether each asked key holds a relation: `viewer` and `admin` on a space for the quotas, `viewer` on `drive/service:root` for the storage, `member` on a share for what is shared, and `editor` on each node of the node list for the machines it reaches |
| a relation written | `PUT /relations` | that a key owns its space, and that a member holds a member share |
| a relation taken off | `DELETE /relations` | a member share ended, or one made and taken back |
| the attachment | `PUT /attachments` | what the drive offers to be linked, stated at start by the service skeleton under the unit's key at the address `env/web.env` names (bmo-app-sdk's `docs/attach.md`) |

- **The objects are this service's own names,** `drive/space:<key>`, `drive/share:<id>` and
  `drive/service:root`, and the node's, `agency/node:<name>`, as the account service's `docs/accounts.md` names
  it; the subjects are `user:<key>`. The account service's own rules decide what implies what and who governs
  whom; this service keeps none of them.
- **The machines are asked in one batch,** every node of the node list at once, and one owner's answer is kept a
  quarter-minute at most, so walking one folder over many pages asks once.
- **An account service that cannot be asked** refuses the route that needs it 503 `access-unchecked`; a
  relation of ownership not written is tried again on the key's next call and at the next start. Where the
  settings name no account service, no relation is written, and a route that needs one is refused 503
  `access-unchecked` alike.

### What it reaches beside the units

- **A hub,** the outside program a hub node's agent attaches to, at the `hubAddress` the node's connection
  names, with its control token read from the `hubTokenFile` for each request: `POST /exec?agent=<agent>`
  to run a POSIX script, `POST /cancel` to stop one, and `POST /upload?path=&agent=` to put an upload's
  bytes onto the node.
- **OpenSSH and SFTP** on this machine, for an ssh node.
- **Garage** over S3, with the AWS profile of the settings.
- **`lsblk`, the mount table and each volume's free space** on this machine.

## Settings

The settings are read at start in layers, each overriding the one before: the defaults, which are the
repository's own `settings.toml` built into the binary; then `settings.toml` and `settings.local.toml`
where they stand in the settings folder, the one `BMO_DRIVE_SETTINGS` names, else the folder above the one
holding the binary (a deployment's root), the start stopping where neither is found; then `BMO_DRIVE_<TABLE>__<KEY>` in the environment. An empty
token lets no caller in with it.

| Table | Key | What it is |
|---|---|---|
| `server` | `listen` | where the service answers, as `host:port` |
| `server` | `token` | the service's token, which the harness and the command present; none where empty |
| `store` | `path` | the SQLite file the share links and the kept events stand in |
| `share` | `address` | the address a link's page stands under; a link's `url` is it, a `/` and the token |
| `share` | `actor` | who the command records as a link's `actorName`; none where empty |
| `owners` | `command` | the owner key the command and the harness plugin act for (「The command」, 「The harness plugin」), which grants nothing: every call made under it is judged by that key's relations like any other; none where empty |
| `accounts` | `address`, `token`, `token_file` | the account service's base address and its server token, asked for every relation (「The account service」): the token itself, or the file holding it where the token stands empty; none where the address is empty |
| `console` | `token` | the console's token, the console's credential (「The console face」); none where empty, which stands no face |
| `console` | `folder` | the console bundle's built folder (「The console face」), `client/dist` where none is set; a relative one is read from where the process starts |
| `storage` | `kind` | where the BMO drive stands: `local` where none is set, `node` or `s3` (`docs/files.md`, 「The BMO drive」) |
| `storage` | `root` | the root folder of the spaces: on this machine for `local`, on the node for `node`; the key prefix in the bucket for `s3` |
| `storage` | `node` | the node of the node list a `node` location stands on |
| `storage` | `bucket` | the bucket of an `s3` location |
| `storage` | `backup` | how the storage is backed up, as the owner decided it: a sentence `GET /storage` answers; none where empty |
| `office` | `callback` | the address the office engine reaches the `/wopi/…` routes at (「Office files」); the server's own where empty |
| `quota` | `default_bytes` | the quota of a space no quota was set for, 5 GiB where none is set |
| `receiver` | `address`, `token` | the receiver's base address and its token, which the hosted tool asks for the account a supervisor acts as (「The hosted tool」); where either stands empty no call of the hosted tool reaches a person, and nothing else this service does reads them |
| `garage` | `config` | Garage's configuration file, `/etc/garage.toml` where none is set |
| `garage` | `profile` | the AWS profile Garage is reached through, `garage` where none is set |
| `protect.posix` | `system`, `top`, `home` | a POSIX machine's protected folders, folders whose own entries are protected, and folders under the login's home |
| `protect.posix` | `home_named` | each `under` (a folder under the home) and `starting` (the word every protected entry's name begins with) |
| `protect.windows` | `system`, `home` | the environment variables naming a Windows machine's protected folders, and folders under the user's profile |
| `protect.garage` | `buckets_starting` | the words a protected bucket's name begins with |
| `protect.local` | `extra` | further folders of this machine, protected with everything in them |

### Settings an earlier install wrote

The install writes `env/drive.toml` only where it does not stand, so an install made before this release read
`[accounts]` holds none. Every deployment therefore runs `bmo-drive settle-settings` before the flip
(`testbed.toml`, step `settle-settings`), and its failure stops the flip. It reads the file the release's
`settings.local.toml` links to: where `[accounts]` names no address, it adds the `WEB_ADDRESS` of bmo-web's
`web.env` beside it; where it holds neither a token nor a token's file, it adds `token_file`, the path of bmo-web's
`web.token` beside it, never the token itself. A `[node]` table, which no release reads, is taken out; every other table and key stands as written. The changed file is
written beside the old one with its mode and read back as this release's settings before it replaces it. The
result must name the account service with a token that reads, and the account service must answer a check with
that token.

## Versions

The version is the set's (bmo-chat's `docs/conventions.md`, 「Versions」), read off the git tag when a build
is made and handed to the build as `BMO_VERSION`; the health, the MCP server and `--version` answer it. The
crate's version, the OpenAPI document's and the console plugin bundle's are a placeholder that never moves,
and a change to this document's routes, fields, codes, command, plugin or settings moves no version.
