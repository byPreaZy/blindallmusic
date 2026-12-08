-- Room-level difficulty (quichante-style): NULL means unfiltered, the
-- legacy behavior. easy keeps only popular tracks (popularity >= 60),
-- hard excludes mega-hits (popularity <= 60), normal keeps everything.
-- Track picking degrades gracefully: if the filtered pool cannot fill
-- a round, remaining slots fall back to the full pool.
-- variant_group links public room instances of the same theme so the
-- home page can show one card with a difficulty picker modal.
ALTER TABLE rooms ADD COLUMN difficulty text NULL
    CHECK (difficulty IN ('easy', 'normal', 'hard'));
ALTER TABLE rooms ADD COLUMN variant_group text NULL;
CREATE INDEX rooms_variant_group_idx ON rooms (variant_group)
    WHERE variant_group IS NOT NULL;
