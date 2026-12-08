-- Popularity score normalized 0-100 per provider scale:
-- deezer: rank / 10000 clamped, spotify: native 0-100. 0 = unknown.
-- Used to bias daily curation toward recognizable tracks.
ALTER TABLE tracks ADD COLUMN popularity integer NOT NULL DEFAULT 0;
CREATE INDEX tracks_popularity_idx ON tracks (popularity) WHERE popularity > 0;
