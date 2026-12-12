-- Whether the link's own relation was written to the account service (docs/files.md, 「Share links」).
ALTER TABLE "file_shares" ADD COLUMN related INTEGER NOT NULL DEFAULT 0;
