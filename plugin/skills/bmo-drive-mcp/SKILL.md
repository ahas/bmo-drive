---
name: bmo-drive-mcp
description: How the bmo-drive MCP tools walk, read, write, copy, move, delete and share the files of a place (the owner's drive, this machine's volumes, its S3-compatible store or a node's volumes), with the arguments each takes.
---

# bmo-drive-mcp

The drive service walks files across places: each owner's own BMO drive, and on the machines the owner
key reaches, this machine's volumes, its S3-compatible store (Garage) and the volumes of the nodes it knows. The
`bmo-drive` MCP server has one tool for each step below; it acts for the one owner key it was started with,
so it is the deployment's own door. The door a person's supervisor is shown is the hosted tool, whose entries
decide the person afresh on every call.

## Places first

Every tool but `drive_places` takes a `placeName`, so start with `drive_places`. It lists the owner's drive
(`drive`), then, where the owner reaches this machine, its volumes (`volume:<mount>`) and its store (`garage`).
Pass `nodeName` to list that node's volumes (`node:<nodeName>:<mount>`) instead. A place whose `reason` is
set cannot be opened now; its `reasonCode` says why.

A path is names joined by `/` from the place's top, never with `.` or `..`.

## Walking and reading

- `drive_entries` with `placeName` and `path` (default: the place's top) lists a folder a page at a time.
  `after` is how many entries were already read, `limit` how many to read, and the answer's `totalCount` how
  many the folder holds. `sort` (`name`, `byteCount`, `changedAt`), `order` and `folders` shape the list.
- `drive_read` with `placeName` and `entryPath` answers a file's bytes in base64. Pass `start` (default: 0)
  and `byteCount` (default and most: 4 MiB). For a longer file, move `start` on by the answer's `byteCount`
  until it reaches `fileByteCount`.

## Changing

- `drive_write` with `placeName`, `entryPath` and base64 `content` writes a whole file. `conflict`
  (`replace`, `refuse`, `rename` or `skip`; default: `replace`) settles a name already taken.
- `drive_folder` with `placeName` and `path` makes a folder.
- `drive_copy` with `placeName`, `paths` (a list) and `to` (the folder they go into) copies entries.
  Pass `toPlaceName` to copy into another place; default: the same place.
- `drive_move` with `placeName`, `entryPath` and `path` (where it goes) renames or moves an entry inside
  its place. To move between places, copy, then delete what was copied.
- `drive_delete` with `placeName` and `entryPath` deletes an entry, a folder with everything in it.
- `drive_folder`, `drive_copy` and `drive_move` refuse a name already taken with `conflict` and the
  colliding `names`, unless you pass `conflict` as `replace`, `rename` (keep both) or `skip`.

## Sharing

`drive_share` with `placeName` and `path` makes a link to one file or folder. Pass `expiresAt` in epoch
milliseconds; default: no end. Pass `actorName` for who makes it. Asking again for the same entry gives back
the link that exists. Hand the person the answer's `url`: it opens a download page, a folder downloading as
a zip.

## Refusals

A tool error's text is JSON with `status`, `code` and `error`, the service's English sentence; a refusal of what
this owner may not do also carries `whoMay`, who may do it, and `next`, the step to take instead, which you tell
the person. Match on `code`:

| Code | What to do |
|---|---|
| `not-found` | Nothing at that place or path. List the folder again with `drive_entries`. |
| `conflict` | The name is taken; the answer's `names` lists them. Call again with `conflict` set to `replace`, `rename` or `skip`, as the person wants. |
| `bad-request`, `bad-name` | The arguments or a new name do not fit. Fix what the sentence names and call again. |
| `outside-place`, `link-loop`, `place-top`, `into-itself` | The path leaves its place, loops, names the place's top, or puts a folder inside itself. Pick another path. |
| `is-folder`, `not-folder`, `folder-taken` | The entry is not the kind the tool takes. List the folder and pick the right entry. |
| `protected` | The location refuses every change; reading it still works. Do not retry; say so. |
| `no-permission`, `forbidden` | This owner may not read or change it. Do not retry; tell the person who may (`whoMay`) and what to do next (`next`). |
| `quota-exceeded` | The write would pass the drive's quota (`usedBytes`, `quotaBytes`). Tell the person; free space first. |
| `bad-expiry` | `expiresAt` has passed. Pass a time in the future, or leave it out. |
| `not-shareable` | Only a file or a folder can be shared. Pick one. |
| `outside-bucket`, `no-bucket`, `bucket-not-file`, `bucket-rename`, `bucket-move` | Garage needs a path inside a bucket, and a bucket is never renamed, moved or read as a file. Fix the path. |
| `garage-closed`, `storage-unready` | The store or the drive cannot be opened now; the sentence says why. Report it; do not retry in a loop. |
| `upstream-failed` | A node or the store did not answer. Try once more, then report the sentence. |
| `failed-io`, `failed` | The file system refused; the sentence says why. Report it. |
| `unauthorized` | The server's token is wrong. Report the sentence; do not retry. |
| no `code` | The service could not be reached. Report the sentence. |
